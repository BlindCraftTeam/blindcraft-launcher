//! BlindCraft Launcher on the desktop: GitHub, downloads, installs, finding installed apps and
//! opening them. Everything a step does is written to the log as it happens.

pub mod alert;
pub mod appearance;
pub mod detect;
pub mod download;
pub mod github;
pub mod github_budget;
pub mod http;
pub mod install;
pub mod launch;
pub mod log;
pub mod nvda;
pub mod paths;
pub mod records;
pub mod remote_zip;
pub mod running;
pub mod shortcut_icon;
pub mod storage;
pub mod system;
pub mod util;

pub use blindcraft_core as core;
