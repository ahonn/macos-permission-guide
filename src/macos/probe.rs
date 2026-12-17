//! Checks whether this process has Full Disk Access or Screen Recording,
//! without showing a prompt. For control of other apps, see [`super::trust`].

use std::{env, fs::File, io::ErrorKind, path::PathBuf};

use objc2_core_graphics::CGPreflightScreenCaptureAccess;

use super::windows;
use crate::grant::Grant;

/// Every Mac has this file, and only Full Disk Access opens it.
const SYSTEM_TCC: &str = "/Library/Application Support/com.apple.TCC/TCC.db";
/// More files that only Full Disk Access opens, under the home folder.
const USER_FILES: [&str; 2] = ["Library/Safari/Bookmarks.plist", "Library/Messages/chat.db"];

/// Whether this process has Full Disk Access, judged by opening files it
/// protects. `None` when none of them exists, so the answer is unknown.
pub fn full_disk_access() -> Option<bool> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let user = home
        .iter()
        .flat_map(|home| USER_FILES.map(|file| home.join(file)));
    let mut denied = None;
    for file in std::iter::once(PathBuf::from(SYSTEM_TCC)).chain(user) {
        match File::open(file) {
            Ok(_) => return Some(true),
            Err(error) if error.kind() == ErrorKind::PermissionDenied => denied = Some(false),
            Err(_) => {}
        }
    }
    denied
}

/// Whether this process may record the screen.
///
/// `CGPreflightScreenCaptureAccess` can keep the answer it gave at launch, so
/// a grant also shows in the window titles of other apps, which macOS gives
/// out only with this access. [`Grant::NeedsRestart`] means the titles are
/// there but the launch answer still says no.
pub fn screen_recording() -> Grant {
    if CGPreflightScreenCaptureAccess() {
        Grant::Granted
    } else if windows::sees_other_titles() {
        Grant::NeedsRestart
    } else {
        Grant::Missing
    }
}
