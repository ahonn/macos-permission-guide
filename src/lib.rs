//! Guides the user through a macOS privacy grant with a tray that sits against
//! System Settings and follows its windows.
//!
//! The crate knows nothing about its host app. The host supplies the text, the
//! app identity and the check that says whether access is granted, so more
//! than one app can use it.
//!
//! - [`pane`]: which System Settings list holds a grant on each macOS version,
//!   and how to open it.
//! - [`text`]: puts System Settings' own labels into the host's text.
//! - `macos`: shows the guide, opens System Settings, and checks grants.

// The modules outside `macos` hold the decisions and have no AppKit
// dependency, so they can be tested anywhere. All geometry uses Quartz global
// coordinates: the origin is the top-left corner of the primary display, and y
// grows downward.

// Only the `macos` module uses most of the decisions.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

mod geometry;
mod grant;
mod layout;
pub mod pane;
mod progress;
mod snapshot;
mod steps;
pub mod text;

#[cfg(target_os = "macos")]
pub mod macos;

pub use grant::Grant;
pub use pane::{Deeplink, OsVersion, Pane};
pub use steps::Step;

#[cfg(target_os = "macos")]
pub use macos::{GuideEvents, GuideSpec, GuideStrings, PermissionGuide};
