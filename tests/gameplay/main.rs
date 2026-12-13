//! One integration binary for the gameplay tests. Each file is a test filter,
//! for example `cargo test --locked --test gameplay -- marina_test::`.
#![cfg(feature = "graphics")]

mod charger_sync;
mod charger_systems_test;
mod day_boundary_hardening_test;
mod demand_systems_test;
mod driver_systems_test;
mod economics_validation_test;
mod energy_simulation_test;
mod energy_trace_test;
mod layout_validation;
mod ledger_integration_test;
mod marina_test;
mod mobile_viewport_test;
mod multi_site_test;
mod power_systems_test;
mod test_utils;
