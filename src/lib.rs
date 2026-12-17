//! Guides the user through a macOS privacy grant with a card that sits beside
//! System Settings and follows its window.
//!
//! The crate knows nothing about its host app. The host supplies the text, the
//! app identity and the check that says whether access is granted, so more
//! than one app can use it.
//!
//! The modules here hold the decisions and have no AppKit dependency, so they
//! can be tested anywhere:
//!
//! - [`pane`]: which System Settings list holds a grant on each macOS version,
//!   and how to open it.
//! - [`grant`]: what the host reports about the grant, and what it needs.
//! - [`snapshot`]: what System Settings is showing, worked out from its window
//!   frames, which need no permission to read.
//! - [`layout`]: where the card goes beside those windows.
//! - [`steps`]: which steps the card lists.
//! - [`progress`]: which of them the user is on.
//! - [`text`]: puts System Settings' own labels into the host's text.
//!
//! The `macos` module draws the card with AppKit and runs it.
//!
//! All geometry uses Quartz global coordinates: the origin is the top-left
//! corner of the primary display, and y grows downward.

pub mod geometry;
pub mod grant;
pub mod layout;
pub mod pane;
pub mod progress;
pub mod sketch;
pub mod snapshot;
pub mod steps;
pub mod text;

#[cfg(target_os = "macos")]
pub mod macos;

pub use geometry::{Point, Rect, Size};
pub use grant::{Grant, Scope};
pub use pane::{Deeplink, OsVersion, Pane};
pub use progress::{Progress, Scene};
pub use snapshot::{SettingsState, SettingsWindows, WindowInfo};
pub use steps::Step;

#[cfg(target_os = "macos")]
pub use macos::{GuideEvents, GuideSpec, GuideStrings, PermissionGuide};
