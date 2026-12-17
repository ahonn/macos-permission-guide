//! The steps the card lists. The host supplies the text for each one.

use crate::{grant::Grant, pane::Pane};

/// One thing the user does in System Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Click "Open System Settings" in the dialog that asking for access
    /// shows before macOS 27.3, while the app is not in the list yet. The
    /// dialog adds the app to the list, switched off.
    OpenSettings,
    /// Turn on the app's switch in the list.
    SwitchOn,
    /// Select the app in the list and click − to take away a grant that does
    /// not cover what the host needs.
    RemoveApp,
    /// Click + below the list.
    AddApp,
    /// Choose the app under "Recently Requested" in the + menu.
    PickApp,
    /// Find the app in the picker that "Choose App…" in the + menu opens.
    /// It stands in for [`Step::PickApp`], so no list includes it.
    LocateApp,
    /// Choose between "Override System Protections" and "Choose Apps". The
    /// text depends on the host's [`Scope`](crate::grant::Scope).
    ChooseScope,
    /// Click OK on each item of the review sheet.
    ConfirmReview,
    /// Click the button under the review sheet's items that saves the grant.
    AllowOverride,
    /// Enter the password or use Touch ID.
    Authenticate,
}

impl Step {
    /// A stable name for the step, for logs and analytics.
    pub fn name(self) -> &'static str {
        match self {
            Step::OpenSettings => "open_settings",
            Step::SwitchOn => "switch_on",
            Step::RemoveApp => "remove_app",
            Step::AddApp => "add_app",
            Step::PickApp => "pick_app",
            Step::LocateApp => "locate_app",
            Step::ChooseScope => "choose_scope",
            Step::ConfirmReview => "confirm_review",
            Step::AllowOverride => "allow_override",
            Step::Authenticate => "authenticate",
        }
    }

    /// The step of a list that `self` takes the place of: itself, except
    /// for [`Step::LocateApp`].
    pub fn listed_as(self) -> Step {
        match self {
            Step::LocateApp => Step::PickApp,
            step => step,
        }
    }
}

/// The steps for `pane`, given the grant the host reports. Steps are in the
/// order the user takes them.
pub fn steps(pane: Pane, grant: Grant) -> &'static [Step] {
    use Step::*;

    match pane {
        // The system dialog puts the app in the list, switched off. It only
        // shows while the app is not in the list, so the guide can start at
        // the switch.
        Pane::Accessibility | Pane::DeviceControl => &[OpenSettings, SwitchOn, Authenticate],
        Pane::ProtectionOverride => match grant {
            // macOS keeps the earlier choice, so the app has to be added again
            // for the user to choose differently.
            Grant::Partial => &[
                RemoveApp,
                AddApp,
                PickApp,
                ChooseScope,
                ConfirmReview,
                AllowOverride,
                Authenticate,
            ],
            Grant::Missing | Grant::Granted | Grant::NeedsRestart => &[
                AddApp,
                PickApp,
                ChooseScope,
                ConfirmReview,
                AllowOverride,
                Authenticate,
            ],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protection_override_starts_with_the_plus_button() {
        let list = steps(Pane::ProtectionOverride, Grant::Missing);
        assert_eq!(list.first(), Some(&Step::AddApp));
        assert_eq!(list.last(), Some(&Step::Authenticate));
        assert!(list.contains(&Step::ChooseScope));
    }

    #[test]
    fn a_partial_grant_is_removed_before_it_is_added_again() {
        let list = steps(Pane::ProtectionOverride, Grant::Partial);
        assert_eq!(&list[..2], &[Step::RemoveApp, Step::AddApp]);
    }

    #[test]
    fn older_lists_only_need_the_dialog_and_the_switch() {
        assert_eq!(
            steps(Pane::DeviceControl, Grant::Missing),
            &[Step::OpenSettings, Step::SwitchOn, Step::Authenticate]
        );
    }
}
