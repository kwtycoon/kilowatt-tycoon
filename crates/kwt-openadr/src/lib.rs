//! Transport-independent OpenADR 3.1. [`Ven`] lets a utility limit the import
//! of a simulated network and reports what its sites used. [`publish`] turns
//! the readings of any site into programs, events and reports.
pub mod publish;
mod ven;

pub use kwt_server::adapter::{CommandRequest, CommandSource};
pub use openleadr_wire as wire;
pub use ven::{CHECKPOINT_VERSION, Config, Outbound, PAGE, Ven};

pub const VERSION: &str = "3.1.0";
