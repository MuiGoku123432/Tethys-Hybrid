//! The ordered stage list (D-05). Adding a stage means a new file under `stages/`,
//! one `pub mod` line and one `PIPELINE` entry here; no existing stage changes.

use crate::pipeline::Stage;

pub mod broad;
pub mod crust;
pub mod preview;
pub mod region;
pub mod relief;
/// The plate-free thin sheet: not a pipeline stage (no `PIPELINE` entry, no world key).
pub mod sheet;
pub mod tectonics;
pub mod uplift;

/// Every stage, in run order (kept on one line so the order reads at a glance).
/// The erosion preview is last and no stage reads it (D-24).
#[rustfmt::skip]
pub static PIPELINE: &[&dyn Stage] =
    &[&tectonics::Tectonics, &crust::Crust, &uplift::Uplift, &relief::Relief, &preview::ErosionPreview];

/// The stage named `name`, if any.
pub fn find(name: &str) -> Option<&'static dyn Stage> {
    PIPELINE.iter().copied().find(|s| s.name() == name)
}
