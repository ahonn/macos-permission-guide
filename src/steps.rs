//! The steps the card lists. The host supplies the text for each one.

use crate::{grant::Grant, pane::Pane};

/// One thing the user does in System Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Drag the app from the band into the list, before macOS 27.3. If the
    /// app is in the list already, turn on its switch instead.
    DragApp,
    /// The drop did not give the grant: an old entry for the app is in the
    /// way. Select it, click −, then drag the app in again. It stands in for
    /// [`Step::DragApp`], so no list includes it.
    ReplaceApp,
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
            Step::DragApp => "drag_app",
            Step::ReplaceApp => "replace_app",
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
    /// for [`Step::LocateApp`] and [`Step::ReplaceApp`].
    pub fn listed_as(self) -> Step {
        match self {
            Step::LocateApp => Step::PickApp,
            Step::ReplaceApp => Step::DragApp,
            step => step,
        }
    }
}

/// The steps for `pane`, given the grant the host reports. Steps are in the
/// order the user takes them.
pub fn steps(pane: Pane, grant: Grant) -> &'static [Step] {
    use Step::*;

    match pane {
        // Dropping the app on the list adds it; macOS asks for the password
        // or Touch ID to save the change.
        Pane::Accessibility | Pane::DeviceControl => &[DragApp, Authenticate],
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
    fn older_lists_take_the_app_by_drag() {
        assert_eq!(
            steps(Pane::DeviceControl, Grant::Missing),
            &[Step::DragApp, Step::Authenticate]
        );
        assert_eq!(Step::ReplaceApp.listed_as(), Step::DragApp);
    }
}
