//! The steps of a grant. The host supplies the text for each one.

use crate::{grant::Grant, pane::Pane};

/// One thing the user does in System Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// Drag the app from the tray into the list, before macOS 27.3. If the
    /// app is in the list already, turn on its switch instead.
    DragApp,
    /// The drop did not give the grant: an old entry for the app is in the
    /// way. Select it, click −, then drag the app in again. It stands in for
    /// [`Step::DragApp`], so no list includes it.
    ReplaceApp,
    /// Select the app in the list and click − to take away a grant that does
    /// not cover what the host needs.
    RemoveApp,
    /// Click the list's row in Privacy & Security, when the link that opens
    /// System Settings stops there.
    OpenList,
    /// Turn on the switch of the app, which its request put in the list.
    TurnOnApp,
    /// Click + below the list.
    AddApp,
    /// Choose the app under "Recently Requested" in the + menu.
    PickApp,
    /// Find the app in a file picker. Some lists open it straight from +. For
    /// [`Pane::ProtectionOverride`] it comes from "Choose App…" in the + menu
    /// and stands in for [`Step::PickApp`]. For
    /// [`Pane::RequestedScreenRecording`] it comes from the + button and
    /// stands in for [`Step::TurnOnApp`].
    LocateApp,
    /// Choose between everything and a part: "Override System Protections"
    /// and "Choose Apps", or "Bypass System Protections" and "Choose
    /// Folders". The text depends on what the host needs.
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
            Step::OpenList => "open_list",
            Step::TurnOnApp => "turn_on_app",
            Step::AddApp => "add_app",
            Step::PickApp => "pick_app",
            Step::LocateApp => "locate_app",
            Step::ChooseScope => "choose_scope",
            Step::ConfirmReview => "confirm_review",
            Step::AllowOverride => "allow_override",
            Step::Authenticate => "authenticate",
        }
    }

    /// Where `self` is in `list`. A step that is not listed can stand in for
    /// another: [`Step::LocateApp`] for [`Step::PickApp`] or
    /// [`Step::TurnOnApp`], and [`Step::ReplaceApp`] for [`Step::DragApp`].
    pub(crate) fn position_in(self, list: &[Step]) -> Option<usize> {
        let position = |step: Step| list.iter().position(|listed| *listed == step);
        position(self).or_else(|| match self {
            Step::LocateApp => position(Step::PickApp).or_else(|| position(Step::TurnOnApp)),
            Step::ReplaceApp => position(Step::DragApp),
            _ => None,
        })
    }
}

/// The steps for `pane`, given the grant the host reports. Steps are in the
/// order the user takes them.
pub(crate) fn steps(pane: Pane, grant: Grant) -> &'static [Step] {
    use Step::*;

    match pane {
        // Dropping the app on the list adds it; macOS asks for the password
        // or Touch ID to save the change.
        Pane::Accessibility
        | Pane::DeviceControl
        | Pane::FullDiskAccess
        | Pane::ScreenRecording => &[DragApp, Authenticate],
        Pane::ReviewedFullDiskAccess => &[
            OpenList,
            AddApp,
            LocateApp,
            ChooseScope,
            ConfirmReview,
            AllowOverride,
            Authenticate,
        ],
        Pane::RequestedScreenRecording => &[TurnOnApp, Authenticate],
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
    }

    #[test]
    fn a_step_stands_in_only_where_it_is_not_listed() {
        let control = steps(Pane::ProtectionOverride, Grant::Missing);
        assert_eq!(
            Step::LocateApp.position_in(control),
            Step::PickApp.position_in(control)
        );
        let disk = steps(Pane::ReviewedFullDiskAccess, Grant::Missing);
        assert_eq!(Step::LocateApp.position_in(disk), Some(2));
        assert_eq!(Step::PickApp.position_in(disk), None);

        let drag = steps(Pane::FullDiskAccess, Grant::Missing);
        assert_eq!(Step::ReplaceApp.position_in(drag), Some(0));
    }
}
