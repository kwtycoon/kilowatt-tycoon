//! Preserve the dispatch price for each delivered interval. A connector's
//! advertised tariff may already have changed by the time a host polls it.
use super::*;

impl Config {
    pub(super) fn tariff(&self, site: LocationId, rate: EnergyRate, at: String) -> Tariff {
        let price = f64::from(micros(rate)) / 1_000_000.;
        Tariff {
            country_code: self.country_code.clone(),
            party_id: self.party_id.clone(),
            id: self.tariff_id(site, rate),
            currency: self.currency.clone(),
            elements: vec![TariffElement {
                price_components: vec![PriceComponent {
                    component_type: if price == 0. {
                        TariffDimensionType::FlatRate
                    } else {
                        TariffDimensionType::Energy
                    },
                    price,
                    step_size: 1,
                }],
                restrictions: None,
            }],
            tax_included: TaxIncluded::No,
            tariff_alt_text: None,
            last_updated: at,
        }
    }
}

// Match the precision advertised in the OCPI price component.
pub(super) fn micros(rate: EnergyRate) -> u32 {
    (f64::from(rate.price_per_kwh) * 1_000_000.).round() as u32
}

fn hours(ticks: u64) -> f64 {
    ticks as f64 / (HZ as f64 * 3600.)
}

pub(super) fn period(
    start: String,
    tariff_id: Option<String>,
    soc_percent: Option<u8>,
) -> ChargingPeriod {
    let mut period = ChargingPeriod {
        start_date_time: start,
        dimensions: vec![
            CdrDimension {
                dimension_type: CdrDimensionType::Energy,
                volume: 0.,
            },
            CdrDimension {
                dimension_type: CdrDimensionType::Power,
                volume: 0.,
            },
        ],
        tariff_id,
    };
    read_battery(&mut period, soc_percent);
    period
}

/// The car's battery at the last reading of this period.
fn read_battery(period: &mut ChargingPeriod, percent: Option<u8>) {
    period.dimensions.truncate(2);
    period.dimensions.extend(percent.map(|n| CdrDimension {
        dimension_type: CdrDimensionType::StateOfCharge,
        volume: f64::from(n),
    }));
}

fn update(period: &mut ChargingPeriod, energy_wh: f64, ticks: u64) {
    let kwh = energy_wh / 1000.;
    period.dimensions[0].volume = kwh;
    // OCPI POWER is the average, including periods of suspension. The live
    // cabinet power remains separately available via meter(session_id).
    period.dimensions[1].volume = if ticks > 0 { kwh / hours(ticks) } else { 0. };
}

/// Only the metered energy is billed here. Average POWER and STATE_OF_CHARGE
/// are session-only dimensions under OCPI 2.3.0 and must not be in the CDR.
fn energy_periods(session: &Session) -> impl Iterator<Item = ChargingPeriod> + '_ {
    session
        .charging_periods
        .iter()
        .map(|period| ChargingPeriod {
            start_date_time: period.start_date_time.clone(),
            tariff_id: period.tariff_id.clone(),
            dimensions: period
                .dimensions
                .iter()
                .filter(|d| d.dimension_type == CdrDimensionType::Energy)
                .cloned()
                .collect(),
        })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Billing {
    from: u64,
    reserved_ticks: u64,
    since: u64,
    opening_wh: f64,
    tariffs: Vec<Tariff>,
}

impl Billing {
    pub(super) fn new(start: u64, reservation: Option<(u64, u64)>) -> Self {
        let (from, contact) = reservation.unwrap_or((start, start));
        Self {
            from,
            reserved_ticks: contact - from,
            since: start,
            opening_wh: 0.,
            tariffs: Vec::new(),
        }
    }

    // The Session clock measures charging. A CDR also includes a prior hold.
    pub(super) fn start_time(&self, clock: &Timeline) -> String {
        clock
            .at(self.from)
            .to_rfc3339_opts(SecondsFormat::Millis, true)
    }

    pub(super) fn duration(&self, end: u64) -> f64 {
        hours(end - self.from)
    }

    pub(super) fn cdr_periods(&self, session: &Session, clock: &Timeline) -> Vec<ChargingPeriod> {
        let hold = (self.reserved_ticks > 0).then(|| ChargingPeriod {
            start_date_time: self.start_time(clock),
            tariff_id: None,
            dimensions: vec![CdrDimension {
                dimension_type: CdrDimensionType::ReservationTime,
                volume: hours(self.reserved_ticks),
            }],
        });
        hold.into_iter().chain(energy_periods(session)).collect()
    }

    pub(super) fn record(
        &mut self,
        config: &Config,
        clock: &Timeline,
        session: &mut Session,
        meter: MeterReading,
        previous_wh: f64,
    ) {
        let list = &mut session.charging_periods;
        let mut current = list.last_mut().expect("session has a charging period");
        if meter.energy_wh > previous_wh
            && let Some(rate) = meter.rate
        {
            let site = meter.session.charger.location;
            let id = config.tariff_id(site, rate);
            if previous_wh == 0. {
                // A zero-power opening has no billable tariff until delivery.
                current.tariff_id = Some(id.clone());
            } else if current.tariff_id.as_ref() != Some(&id) {
                // A sample arrives at the end of its interval, which lasts one
                // tick unless it says otherwise. The new price applies to all
                // of its Wh.
                let opening = meter.since.unwrap_or(clock.tick.saturating_sub(1));
                let boundary = opening.clamp(self.since, clock.tick);
                update(
                    current,
                    previous_wh - self.opening_wh,
                    boundary - self.since,
                );
                self.opening_wh = previous_wh;
                self.since = boundary;
                let start = clock
                    .at(boundary)
                    .to_rfc3339_opts(SecondsFormat::Millis, true);
                list.push(period(start, Some(id.clone()), None));
                current = list.last_mut().unwrap();
            }
            if !self.tariffs.iter().any(|t| t.id == id) {
                self.tariffs
                    .push(config.tariff(site, rate, current.start_date_time.clone()));
            }
        }
        update(
            current,
            meter.energy_wh - self.opening_wh,
            clock.tick - self.since,
        );
        read_battery(current, meter.soc_percent);
    }

    pub(super) fn close(
        &mut self,
        config: &Config,
        site: LocationId,
        session: &mut Session,
        billed: bool,
    ) -> Vec<Tariff> {
        if !billed || self.tariffs.is_empty() {
            // An unpaid departure still has a real register and energy. The
            // settled record must not invite the peer to invoice that energy.
            let free = config.tariff(
                site,
                EnergyRate {
                    mode: None,
                    price_per_kwh: 0.,
                },
                session.start_date_time.clone(),
            );
            for period in &mut session.charging_periods {
                period.tariff_id = Some(free.id.clone());
            }
            self.tariffs = vec![free];
        }
        std::mem::take(&mut self.tariffs)
    }

    pub(super) fn valid(
        &self,
        session: &Session,
        started: u64,
        clock: &Timeline,
        cdr: Option<&Cdr>,
    ) -> bool {
        if self.from > started
            || self.reserved_ticks > started - self.from
            || self.since < started
            || self.since > clock.tick
        {
            return false;
        }
        let periods = &session.charging_periods;
        let tariffs = if let Some(bill) = cdr {
            let Some(end) = wire::timestamp(&bill.end_date_time).map(|t| clock.tick_at(t)) else {
                return false;
            };
            if bill.id != session.id
                || bill.start_date_time != self.start_time(clock)
                || Some(&bill.end_date_time) != session.end_date_time.as_ref()
                || end < started
                || end > clock.tick
                || bill.total_time != self.duration(end)
                || bill.session_id.as_ref() != Some(&session.id)
                || bill.total_energy != session.kwh
                || bill.currency != session.currency
                || Some(&bill.total_cost) != session.total_cost.as_ref()
                || bill.total_energy_cost.as_ref() != session.total_cost.as_ref()
                || bill.charging_periods != self.cdr_periods(session, clock)
            {
                return false;
            }
            &bill.tariffs
        } else {
            &self.tariffs
        };
        !periods.is_empty()
            && self.opening_wh >= 0.
            && self.opening_wh <= session.kwh * 1000. + 1e-8
            && periods.iter().all(|p| {
                (session.kwh == 0. || tariffs.iter().any(|t| Some(&t.id) == p.tariff_id.as_ref()))
                    && matches!(&p.dimensions[..], [e, w, rest @ ..]
                    if e.dimension_type == CdrDimensionType::Energy && e.volume >= 0.
                    && w.dimension_type == CdrDimensionType::Power && w.volume >= 0.
                    && match rest {
                        [] => true,
                        [soc] => soc.dimension_type == CdrDimensionType::StateOfCharge
                            && (0. ..=100.).contains(&soc.volume),
                        _ => false,
                    })
            })
            && (periods.iter().map(|p| p.dimensions[0].volume).sum::<f64>() - session.kwh).abs()
                < 1e-8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One reading can cover many ticks. Its price applies from its start.
    #[test]
    fn a_new_price_applies_from_the_start_of_its_interval() {
        let config = Config::default();
        let network = Network::new(vec![kwt_server::Config::accelerated(
            1,
            kwt_server::Layout::Express,
        )])
        .unwrap();
        let mut clock = Timeline::new(&network, network.epoch()).unwrap();
        let outlet = network.locations().next().unwrap().outlets[0].clone();
        let charger = outlet.charger_id;
        let reading = |since, wh: f64, price| MeterReading {
            session: SessionId { charger, serial: 1 },
            attempt: AttemptId {
                connector: outlet.connector_id(0).unwrap(),
                number: 1,
            },
            power_kw: 60.,
            rate: Some(EnergyRate {
                mode: None,
                price_per_kwh: price,
            }),
            since: Some(since),
            meter_wh: wh,
            energy_wh: wh,
            soc_percent: Some(40 + (wh / 1000.) as u8),
        };
        let mut session: Session = serde_json::from_value(json!({
            "country_code":"US","party_id":"KWT","id":"1","start_date_time":"","kwh":0,
            "cdr_token":{"country_code":"US","party_id":"KWT","uid":"1","type":"OTHER","contract_id":"1"},
            "auth_method":"WHITELIST","location_id":"1","evse_uid":"1","connector_id":"1",
            "currency":"USD","charging_periods":[period(String::new(), None, Some(40))],
            "status":"ACTIVE","last_updated":""
        }))
        .unwrap();
        let mut billing = Billing::new(0, None);
        clock.tick = 60 * HZ;
        billing.record(&config, &clock, &mut session, reading(0, 1000., 0.4), 0.);
        clock.tick = 120 * HZ;
        let next = reading(60 * HZ, 3000., 0.6);
        billing.record(&config, &clock, &mut session, next, 1000.);
        let [first, second] = &session.charging_periods[..] else {
            panic!("two prices need two periods");
        };
        let volumes = |p: &ChargingPeriod| (p.dimensions[0].volume, p.dimensions[1].volume);
        assert_eq!(volumes(first), (1., 60.));
        assert_eq!(volumes(second), (2., 120.));
        assert_eq!(first.dimensions[2].volume, 41.);
        assert_eq!(second.dimensions[2].volume, 43.);
        let start = clock
            .at(60 * HZ)
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        assert_eq!(second.start_date_time, start);
    }
}
