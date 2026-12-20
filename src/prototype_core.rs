//! Library root for the opt-in package. The original binary compiles the same
//! files in place, including its own test modules and additional UI fixtures.
//! The Stats model and job enum still reference the other service panels.
pub mod automation;
pub mod builds;
pub mod capture;
pub mod champ_select;
pub mod client_performance;
pub mod controls;
pub mod game;
pub mod lcu;
pub mod misc;
pub mod patch;
pub mod preferences;
pub mod private_room;
// Preferences needs the serialized configuration, not the automation worker.
#[path = "ready/config.rs"]
pub mod ready;
pub mod reports;
pub mod stats;
pub mod windows_ops;
