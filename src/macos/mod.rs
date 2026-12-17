//! The AppKit side: reads System Settings' windows, draws the tray, and asks
//! macOS about the grant.
//!
//! [`PermissionGuide`] lives on the main thread. [`settings`], [`probe`] and
//! [`trust`] work from any thread.

mod guide;
mod labels;
pub mod probe;
pub mod settings;
mod tray;
pub mod trust;
mod views;
mod windows;

pub use guide::{GuideEvents, GuideSpec, GuideStrings, PermissionGuide};

use objc2_foundation::NSProcessInfo;

use crate::OsVersion;

/// The running macOS version, to pick the list with
/// [`Pane::control_apps`](crate::Pane::control_apps) and its siblings.
pub fn os_version() -> OsVersion {
    let version = NSProcessInfo::processInfo().operatingSystemVersion();
    OsVersion::new(
        version.majorVersion as u32,
        version.minorVersion as u32,
        version.patchVersion as u32,
    )
}
