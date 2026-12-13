//! Keep the campaign's serialized rate card on the engine's durable requests.
pub use kwt_engine::technician::{
    RepairRequestId, RepairRequestSource, RepairRequestStatus, RepairResolution,
};
pub type RepairRequest = kwt_engine::technician::RepairRequest<super::TechnicianRate>;
pub type RepairRequestRegistry =
    kwt_engine::technician::RepairRequestRegistry<super::TechnicianRate>;
