//! BlindCraft Launcher's core: the list of BlindCraft apps, GitHub releases, which release file
//! fits this computer, and version numbers. Nothing here touches the network or the disk.

pub mod catalog;
pub mod markdown;
pub mod nvda_list;
pub mod platform;
pub mod release;
pub mod version;

pub use catalog::App;
pub use platform::{Arch, Os, PackageKind};
pub use release::{Asset, Release};
pub use version::Version;
