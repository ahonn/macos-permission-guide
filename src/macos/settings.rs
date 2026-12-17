//! Finds and opens System Settings, and the agents that ask for the password
//! or Touch ID on its behalf.

use std::{thread, time::Duration};

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSString, NSURL};

use super::windows;
use crate::pane::Pane;

pub const BUNDLE_ID: &str = "com.apple.systempreferences";
/// The extension that draws Privacy & Security, including the + menu of its
/// lists. Its process name follows the system language; its bundle ID does not.
const PANE_BUNDLE_ID: &str = "com.apple.settings.PrivacySecurity.extension";
/// The agents that show the password and Touch ID prompts.
const AUTH_AGENT_BUNDLE_IDS: [&str; 2] = [
    "com.apple.SecurityAgent",
    "com.apple.LocalAuthentication.UIAgent",
];
/// System Settings that was not running restores the pane it showed last
/// and may ignore the link it was opened with, so the link is opened again
/// after these delays.
const COLD_START_RETRIES: [Duration; 2] = [Duration::from_millis(350), Duration::from_millis(850)];

/// System Settings' process identifier, if it is running.
pub fn pid() -> Option<i32> {
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        BUNDLE_ID,
    ));
    apps.iter()
        .find(|app| !app.isTerminated())
        .map(|app| app.processIdentifier())
}

/// The process identifiers of the Privacy & Security extension.
pub fn pane_pids() -> Vec<i32> {
    pids(PANE_BUNDLE_ID)
}

fn pids(bundle_id: &str) -> Vec<i32> {
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle_id))
        .iter()
        .filter(|app| !app.isTerminated())
        .map(|app| app.processIdentifier())
        .collect()
}

/// Whether a password or Touch ID prompt of macOS's authentication agents is
/// on screen. The agents keep running between prompts, so only their windows
/// tell.
pub fn auth_prompt_open() -> bool {
    auth_prompt_among(&windows::on_screen())
}

/// Whether one of `on_screen` belongs to an authentication agent.
pub(super) fn auth_prompt_among(on_screen: &[windows::OwnedWindow]) -> bool {
    let agents: Vec<i32> = AUTH_AGENT_BUNDLE_IDS
        .iter()
        .flat_map(|id| pids(id))
        .collect();
    !agents.is_empty() && on_screen.iter().any(|window| agents.contains(&window.pid))
}

/// Whether the frontmost app is this process.
pub fn is_self_frontmost() -> bool {
    is_frontmost(std::process::id() as i32)
}

/// Whether the frontmost app is the process `pid`.
pub fn is_frontmost(pid: i32) -> bool {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .is_some_and(|app| app.processIdentifier() == pid)
}

/// Opens the list for `pane`. Returns false when macOS refuses the link.
///
/// When System Settings was not running, the link is opened twice more in
/// the next second, on another thread: on a cold start System Settings may
/// show the pane it showed last instead.
pub fn open(pane: Pane) -> bool {
    let url = pane.deeplink().url();
    let cold = pid().is_none();
    if !open_url(url) {
        return false;
    }
    if cold {
        thread::spawn(move || {
            for delay in COLD_START_RETRIES {
                thread::sleep(delay);
                open_url(url);
            }
        });
    }
    true
}

fn open_url(url: &str) -> bool {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return false;
    };
    NSWorkspace::sharedWorkspace().openURL(&url)
}
