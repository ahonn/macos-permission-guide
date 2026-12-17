//! The System Settings lists that hold a grant, and how each macOS version
//! names and opens them.
//!
//! Each variant of [`Pane`] is a list as one range of macOS versions shows it.
//! Pick it with [`Pane::control_apps`], [`Pane::full_disk_access`] or
//! [`Pane::screen_recording`].

/// The first macOS with System Settings. The guide only knows its windows:
/// System Preferences, before it, is laid out differently and has not been
/// measured.
const FIRST_GUIDED: OsVersion = OsVersion::new(13, 0, 0);

/// The first macOS whose lists take apps through their + button instead of a
/// drop.
const FIRST_WITHOUT_DROPS: OsVersion = OsVersion::new(27, 3, 0);

/// Whether the guide can lead the user on `os`.
pub fn has_guide(os: OsVersion) -> bool {
    os >= FIRST_GUIDED
}

/// A macOS version, compared field by field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct OsVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl OsVersion {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

/// The Privacy & Security list that holds a grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    /// Accessibility, before macOS 27.
    Accessibility,
    /// Device Control and Data Access, macOS 27.0 to 27.2. Only the name
    /// changed: a request still shows the system dialog.
    DeviceControl,
    /// System & App Protection Override, macOS 27.3 and later. A request
    /// shows no dialog. The user adds the app with the list's + button, then
    /// allows it to control all apps or only chosen ones.
    ProtectionOverride,
    /// Full Disk Access, before macOS 27.3.
    FullDiskAccess,
    /// Full Disk Access, macOS 27.3 and later. The + button opens a file
    /// picker. After that the user chooses between all data and some folders,
    /// and reviews the choice, as in [`Pane::ProtectionOverride`].
    ReviewedFullDiskAccess,
    /// Screen Recording, before macOS 27.3. macOS 15 renamed it to Screen &
    /// System Audio Recording.
    ScreenRecording,
    /// Screen & System Audio Recording, macOS 27.3 and later. The host calls
    /// `CGRequestScreenCaptureAccess` before it opens the list: that lists the
    /// app with its switch off, and the user turns it on.
    RequestedScreenRecording,
}

/// How far a System Settings link reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deeplink {
    /// The link opens the list itself.
    Exact(&'static str),
    /// Apps report that the link opens the list, but Apple does not document
    /// it, so the guide must also work when it stops at Privacy & Security.
    Undocumented(&'static str),
}

impl Deeplink {
    pub fn url(&self) -> &'static str {
        match self {
            Deeplink::Exact(url) | Deeplink::Undocumented(url) => url,
        }
    }
}

const ACCESSIBILITY_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
const FULL_DISK_ACCESS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
const SCREEN_RECORDING_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

impl Pane {
    /// The list that holds the grant for controlling other apps on `os`.
    pub fn control_apps(os: OsVersion) -> Pane {
        if os >= FIRST_WITHOUT_DROPS {
            Pane::ProtectionOverride
        } else if os >= OsVersion::new(27, 0, 0) {
            Pane::DeviceControl
        } else {
            Pane::Accessibility
        }
    }

    /// The list that holds Full Disk Access on `os`.
    pub fn full_disk_access(os: OsVersion) -> Pane {
        if os >= FIRST_WITHOUT_DROPS {
            Pane::ReviewedFullDiskAccess
        } else {
            Pane::FullDiskAccess
        }
    }

    /// The list that holds Screen Recording on `os`.
    pub fn screen_recording(os: OsVersion) -> Pane {
        if os >= FIRST_WITHOUT_DROPS {
            Pane::RequestedScreenRecording
        } else {
            Pane::ScreenRecording
        }
    }

    pub fn deeplink(&self) -> Deeplink {
        match self {
            Pane::Accessibility | Pane::DeviceControl => Deeplink::Exact(ACCESSIBILITY_URL),
            // macOS 27.3 still resolves the old anchor to the new list for
            // most reporters, but one report on the release candidate says
            // it stops at Privacy & Security.
            Pane::ProtectionOverride => Deeplink::Undocumented(ACCESSIBILITY_URL),
            Pane::FullDiskAccess => Deeplink::Exact(FULL_DISK_ACCESS_URL),
            // On macOS 27.3 (26C60) the link stops at Privacy & Security, so
            // the steps start with `Step::OpenList`.
            Pane::ReviewedFullDiskAccess => Deeplink::Undocumented(FULL_DISK_ACCESS_URL),
            Pane::ScreenRecording | Pane::RequestedScreenRecording => {
                Deeplink::Exact(SCREEN_RECORDING_URL)
            }
        }
    }

    /// Whether the guide has the user drag the app into the list. From macOS
    /// 27.3 the user adds apps with the list's + button instead: System & App
    /// Protection Override refuses drops.
    pub fn accepts_drop(&self) -> bool {
        match self {
            Pane::Accessibility
            | Pane::DeviceControl
            | Pane::FullDiskAccess
            | Pane::ScreenRecording => true,
            Pane::ProtectionOverride
            | Pane::ReviewedFullDiskAccess
            | Pane::RequestedScreenRecording => false,
        }
    }

    /// How many items the review sheet lists, each with its own OK. Zero for
    /// lists without a review.
    pub(crate) fn review_items(&self) -> u32 {
        match self {
            Pane::ProtectionOverride => 5,
            Pane::ReviewedFullDiskAccess => 3,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_apps_follows_the_macos_renames() {
        assert_eq!(
            Pane::control_apps(OsVersion::new(26, 4, 0)),
            Pane::Accessibility
        );
        assert_eq!(
            Pane::control_apps(OsVersion::new(27, 0, 0)),
            Pane::DeviceControl
        );
        assert_eq!(
            Pane::control_apps(OsVersion::new(27, 2, 1)),
            Pane::DeviceControl
        );
        assert_eq!(
            Pane::control_apps(OsVersion::new(27, 3, 0)),
            Pane::ProtectionOverride
        );
        assert_eq!(
            Pane::control_apps(OsVersion::new(28, 0, 0)),
            Pane::ProtectionOverride
        );
    }

    #[test]
    fn every_list_stops_taking_drops_in_27_3() {
        let before = OsVersion::new(27, 2, 1);
        let after = OsVersion::new(27, 3, 0);
        for list in [
            Pane::control_apps,
            Pane::full_disk_access,
            Pane::screen_recording,
        ] {
            assert!(list(before).accepts_drop());
            assert!(!list(after).accepts_drop());
        }
    }

    #[test]
    fn the_guide_starts_with_system_settings() {
        assert!(!has_guide(OsVersion::new(12, 7, 6)));
        assert!(has_guide(OsVersion::new(13, 0, 0)));
        assert!(has_guide(OsVersion::new(27, 3, 0)));
    }

    #[test]
    fn protection_override_needs_the_plus_button() {
        let pane = Pane::ProtectionOverride;
        assert!(!pane.accepts_drop());
        assert!(Pane::DeviceControl.accepts_drop());
        assert!(matches!(pane.deeplink(), Deeplink::Undocumented(_)));
    }
}
