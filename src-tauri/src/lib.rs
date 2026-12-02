pub mod clipboard;
pub mod config_sync;
#[cfg(feature = "desktop")]
mod desktop;
mod gesture;
mod pin;
pub mod preferences;
pub mod privacy;
pub mod service;
#[cfg(feature = "desktop")]
mod socket;
#[cfg(test)]
mod stdio_tests;
#[cfg(feature = "desktop")]
pub use desktop::run;
