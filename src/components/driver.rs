//! The host supplies the installed cabinet and its present lead condition.
pub use kwt_engine::driver::*;

impl Outlet for super::Charger {
    fn available_for(&self, port: VehiclePort) -> Option<(super::ChargerType, f32)> {
        let head = self.head_for(port)?;
        Some((self.charger_type, self.capacity_at_head(Some(head))))
    }
}
