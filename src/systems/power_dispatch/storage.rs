#[cfg(test)]
mod tests {
    use crate::resources::{BessMode, SiteState, SolarExportPolicy};
    fn dispatch(site: &mut SiteState, end: f32, seconds: f32, kw: f32, kva: f32) -> f32 {
        let dispatch = kwt_engine::dispatch::Dispatch {
            tariff: &site.site_energy_config,
            meter: &site.utility_meter,
            solar_kw: site.solar_state.current_generation_kw,
            limit_kva: site.dispatch_limit_kva(),
            import_limit_kw: None,
            end,
            seconds,
            export_multiplier: site.grid_events.current_export_multiplier(),
            solar_policy: site.service_strategy.solar_export_policy,
        };
        dispatch.storage(&mut site.bess_state, kw, kva)
    }
    use crate::resources::{GridEventType, SiteArchetype, SiteId};
    fn site(mode: BessMode) -> SiteState {
        let mut site = SiteState::new(
            SiteId(1),
            SiteArchetype::Dirtworks,
            "Test".into(),
            500.,
            1.,
            3,
            (30, 20),
        );
        site.bess_state.add_capacity(200., 60.);
        site.bess_state.mode = mode;
        site
    }
    #[test]
    fn tou_retains_an_emergency_reserve_and_paces_both_directions() {
        let mut s = site(BessMode::TouArbitrage);
        let buy = -dispatch(&mut s, 0., 60., 0., 0.);
        assert!((buy - 100. / 0.9 / 9.).abs() < 0.01);
        s.utility_meter.peak_without_refill_kw = 25.;
        assert!((dispatch(&mut s, 0., 60., 23., 24.) + 2.).abs() < 0.001);
        s.bess_state.soc_kwh = 100.;
        let kw = dispatch(&mut s, 9. * 3600., 60., 100., 105.);
        assert!((kw - 80. / 12.).abs() < 0.01);
        s.grid_events.active_event = Some(GridEventType::Brownout);
        s.bess_state.mode = BessMode::GridExport;
        for _ in 0..100 {
            dispatch(&mut s, 0., 60., 0., 0.);
        }
        assert!((s.bess_state.soc_kwh - 20.).abs() < 0.001);
    }
    #[test]
    fn solar_fills_first_and_refill_cannot_ratchet_its_own_peak() {
        let mut s = site(BessMode::PeakShaving);
        s.utility_meter.peak_without_refill_kw = 40.;
        s.utility_meter.peak_demand_kw = 70.;
        assert!((dispatch(&mut s, 0., 60., 30., 32.) + 10.).abs() < 0.001);
        s.solar_state.current_generation_kw = 45.;
        assert!((dispatch(&mut s, 0., 60., 30., 32.) + 15.).abs() < 0.001);
        s.service_strategy.solar_export_policy = SolarExportPolicy::MaxExport;
        assert_eq!(dispatch(&mut s, 0., 60., 30., 32.), 0.);
    }
}
