//! Transport-independent OpenADR 3.1. [`Ven`] lets a utility limit the import
//! of a simulated network and reports what its sites used. [`publish`] turns
//! the readings of any site into programs, events and reports.
pub mod publish;
mod ven;

pub use kwt_server::adapter::{CommandRequest, CommandSource};
pub use openleadr_wire as wire;
pub use ven::{CHECKPOINT_VERSION, Config, Outbound, PAGE, Ven};

pub const VERSION: &str = "3.1.0";

/// Logical VTN paths relative to the host's configured base URL.
pub mod path {
    pub const VENS: &str = "vens";
    pub const RESOURCES: &str = "resources";
    pub const REPORTS: &str = "reports";
    pub const EVENTS: &str = "events";
}

/// A VEN repeats the targets parameter for each participating site.
pub mod query {
    pub const TARGETS: &str = "targets";
    pub const PROGRAM_ID: &str = "programID";
    pub const SKIP: &str = "skip";
    pub const LIMIT: &str = "limit";
}
