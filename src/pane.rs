//! The System Settings lists that hold a grant, and how each macOS version
//! names and opens them.
//!
//! Only the list for controlling other apps is described so far. Full Disk
//! Access and Screen Recording join when a host needs them.

/// The first macOS with System Settings. The guide only knows its windows:
/// System Preferences, before it, is laid out differently and has not been
/// measured.
const FIRST_GUIDED: OsVersion = OsVersion::new(13, 0, 0);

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

/// The Privacy & Security list that lets an app control other apps.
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

impl Pane {
    /// The list that holds the grant for controlling other apps on `os`.
    pub fn control_apps(os: OsVersion) -> Pane {
        if os >= OsVersion::new(27, 3, 0) {
            Pane::ProtectionOverride
        } else if os >= OsVersion::new(27, 0, 0) {
            Pane::DeviceControl
        } else {
            Pane::Accessibility
        }
    }

    pub fn deeplink(&self) -> Deeplink {
        match self {
            Pane::Accessibility | Pane::DeviceControl => Deeplink::Exact(ACCESSIBILITY_URL),
            // macOS 27.3 still resolves the old anchor to the new list for
            // most reporters, but one report on the release candidate says
            // it stops at Privacy & Security.
            Pane::ProtectionOverride => Deeplink::Undocumented(ACCESSIBILITY_URL),
        }
    }

    /// Whether the list takes an app dragged into it. macOS 27.3 refuses
    /// drops on System & App Protection Override; the user adds apps with
    /// its + button instead.
    pub fn accepts_drop(&self) -> bool {
        match self {
            Pane::Accessibility | Pane::DeviceControl => true,
            Pane::ProtectionOverride => false,
        }
    }

    /// Whether asking for access shows a system dialog that leads the user to
    /// the list. On macOS 27.3 the request only lists the app under
    /// "Recently Requested" in the + menu.
    pub fn request_shows_dialog(&self) -> bool {
        !matches!(self, Pane::ProtectionOverride)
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
    fn the_guide_starts_with_system_settings() {
        assert!(!has_guide(OsVersion::new(12, 7, 6)));
        assert!(has_guide(OsVersion::new(13, 0, 0)));
        assert!(has_guide(OsVersion::new(27, 3, 0)));
    }

    #[test]
    fn protection_override_needs_the_plus_button() {
        let pane = Pane::ProtectionOverride;
        assert!(!pane.accepts_drop());
        assert!(!pane.request_shows_dialog());
        assert!(matches!(pane.deeplink(), Deeplink::Undocumented(_)));
    }
}
