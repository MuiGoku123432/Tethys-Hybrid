//! The ordered stage list (D-05). Adding a stage means a new file under `stages/`,
//! one `pub mod` line and one `PIPELINE` entry here; no existing stage changes.

use crate::pipeline::Stage;

pub mod crust;
pub mod relief;
pub mod uplift;

/// Every stage, in run order.
pub static PIPELINE: &[&dyn Stage] = &[&crust::Crust, &uplift::Uplift, &relief::Relief];

/// The stage named `name`, if any.
pub fn find(name: &str) -> Option<&'static dyn Stage> {
    PIPELINE.iter().copied().find(|s| s.name() == name)
}
