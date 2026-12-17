//! The AppKit side: reads System Settings' windows, draws the card, and asks
//! macOS about the grant. Everything here runs on the main thread.

mod card;
mod guide;
mod labels;
mod pointer;
pub mod settings;
mod tray;
pub mod trust;
mod windows;

pub use guide::{GuideEvents, GuideSpec, GuideStrings, PermissionGuide};
