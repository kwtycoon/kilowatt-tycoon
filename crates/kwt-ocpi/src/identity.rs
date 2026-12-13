//! Stable public identifiers. A host sharing a CPO identity allocates a
//! distinct three-character code per network and persists the assignment.
use super::*;

fn digits(mut n: u64) -> String {
    let mut value = Vec::new();
    loop {
        value.push(
            char::from_digit((n % 36) as u32, 36)
                .unwrap()
                .to_ascii_uppercase(),
        );
        n /= 36;
        if n == 0 {
            break;
        }
    }
    value.into_iter().rev().collect()
}

pub fn evse_uid(charger: ChargerId) -> String {
    format!(
        "{}-{}",
        digits(u64::from(charger.location.0)),
        digits(charger.serial)
    )
}
pub fn session_id(session: SessionId) -> String {
    // 7 + 1 + 13 + 1 + 13 characters at maximum.
    format!("{}-{}", evse_uid(session.charger), digits(session.serial))
}

impl Config {
    fn scope(&self, id: String) -> String {
        match &self.network_code {
            Some(code) => format!("{code}-{id}"),
            None => id,
        }
    }

    pub fn location_id(&self, site: LocationId) -> String {
        self.scope(types::location_id(site))
    }

    pub fn tariff_id(&self, site: LocationId, rate: EnergyRate) -> String {
        let name = match rate.mode {
            Some(mode) => types::tariff_id(site, mode),
            None if rate.price_per_kwh == 0. => format!("KWT-FREE-{}", site.0),
            None => format!("KWT-FLEET-{}", site.0),
        };
        // The widest mode and site plus an optional network code still fit
        // in 36 characters. A price change gives the next period a new ID.
        self.scope(format!("{name}-{:08X}", billing::micros(rate)))
    }

    pub fn evse_uid(&self, charger: ChargerId) -> String {
        self.scope(evse_uid(charger))
    }

    // No physical sale number exists at reservation time. The dot keeps
    // these IDs disjoint from all unreserved sessions, even after a move.
    pub(super) fn reservation_id(&self, serial: u64) -> String {
        self.scope(format!("R.{}", digits(serial)))
    }

    /// A Session and its normal CDR both allow 36 characters. Fixed widths
    /// preserve all 32 + 64 + 64 bits. Legacy IDs always contain hyphens.
    pub fn session_id(&self, session: SessionId) -> String {
        let Some(code) = &self.network_code else {
            return session_id(session);
        };
        format!(
            "{code}{:0>7}{:0>13}{:0>13}",
            digits(u64::from(session.charger.location.0)),
            digits(session.charger.serial),
            digits(session.serial)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_ids_are_disjoint_at_full_width() {
        let mut config = Config::default();
        let site = LocationId(u32::MAX);
        let charger = ChargerId {
            location: site,
            serial: u64::MAX,
        };
        let sale = SessionId {
            charger,
            serial: u64::MAX,
        };
        assert_eq!(config.session_id(sale), session_id(sale));
        assert_eq!(config.evse_uid(charger), evse_uid(charger));
        for invalid in ["", "01", "a0A", "A-B", "AAλ", "0000"] {
            config.network_code = Some(invalid.into());
            assert!(config.validate().is_err());
        }
        config.network_code = Some("001".into());
        config.validate().unwrap();
        let key = config.session_id(sale);
        assert_eq!(key.len(), 36);
        assert!(!key.contains('-'));
        assert!(config.evse_uid(charger).len() <= 36);
        assert!(config.location_id(site).len() <= 36);
        assert!(
            config
                .tariff_id(
                    site,
                    EnergyRate {
                        mode: Some(kwt_server::PricingMode::CostPlus),
                        price_per_kwh: 0.95
                    }
                )
                .len()
                <= 36
        );
        let next = SessionId {
            serial: sale.serial - 1,
            ..sale
        };
        assert_ne!(key, config.session_id(next));
        config.network_code = Some("002".into());
        assert_ne!(key, config.session_id(sale));
    }
}
