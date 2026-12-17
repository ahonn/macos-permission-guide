//! Works out which step the user is on from what System Settings shows.
//!
//! The guide cannot read System Settings' controls: the host has no
//! Accessibility access yet, and System & App Protection Override hides its
//! controls from Accessibility clients anyway. Window frames are all it has.
//! Measured on macOS 27.3 (26C60):
//!
//! - The + menu is a pop-up menu window (layer 101) of the Privacy & Security
//!   extension process, not of System Settings. Recently Requested is a
//!   section of that menu, not a submenu.
//! - Picking the app opens a dialog window of System Settings, 540×338, that
//!   offers Override System Protections and Choose Apps.
//! - Choosing grows the same window into the review list: 540×712 and 540×785
//!   in two runs, so its height follows the content.
//! - Other… in the menu opens an app picker instead, a wide window (744×372).
//! - Touch ID or the password opens a second, narrow window (260×337), or a
//!   window of macOS's authentication agents.
//! - All of them close once the grant is saved.
//!
//! The review list does not change its frame as the user clicks its OKs, so
//! the guide counts clicks on the column of OKs instead. The click counter
//! and the pointer's location need no permission to read.
//!
//! Full Disk Access on macOS 27.3 goes the same way, with these differences:
//!
//! - The link to it stops at Privacy & Security, whose window has the same
//!   frame as the list's. The user's click in the page tells the two apart.
//! - The + button opens a file picker (892×448) instead of a menu.
//! - The scope dialog is 540×320. The review list is 540×769 with 3 items.
//!
//! Screen & System Audio Recording on macOS 27.3 is still a list of switches.
//! The app's request lists it with its switch off. The + button is there too:
//! it asks for the password or Touch ID, then opens the same file picker.
//!
//! Before macOS 27.3 the user drags the app from the tray into the list, and
//! macOS asks for the password or Touch ID. The tray reports where a window
//! took the app. A drop on System Settings that brings no grant points to an
//! old entry for the app in the list, which the user must remove first.

use crate::{
    geometry::{Point, Rect},
    grant::Grant,
    layout::{Align, Edge, GAP},
    pane::Pane,
    snapshot::WindowInfo,
    steps::{steps, Step},
};

/// What System Settings shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// System Settings' main window, if it is on screen.
    pub window: Option<Rect>,
    /// The pop-up menu of System Settings or of its pane, if one is open.
    pub menu: Option<Rect>,
    /// System Settings' other content windows: dialogs and the password
    /// prompt.
    pub dialogs: Vec<WindowInfo>,
    /// A window of macOS's authentication agents is up: Touch ID or a
    /// password prompt that System Settings does not own.
    pub prompt: bool,
    /// Before macOS 27.3: where a window took the app the user dragged from
    /// the tray, since the last scene. It can be any app's window.
    pub dropped: Option<Point>,
    /// Left clicks anywhere since the last scene, if any.
    pub click: Option<Click>,
}

/// Left clicks since the last scene: how many, and where the pointer is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub count: u32,
    pub at: Point,
}

impl Scene {
    /// The largest of the scope dialog and the review list, if one is open.
    fn dialog(&self) -> Option<&WindowInfo> {
        self.dialogs
            .iter()
            .filter(|w| (PROMPT_MAX_WIDTH..=DIALOG_MAX_WIDTH).contains(&w.bounds.width))
            .max_by(|a, b| a.bounds.area().total_cmp(&b.bounds.area()))
    }

    /// The app picker, if it is up.
    fn picker(&self) -> Option<&WindowInfo> {
        self.dialogs
            .iter()
            .find(|w| w.bounds.width > DIALOG_MAX_WIDTH)
    }

    /// The password prompt of System Settings or an authentication agent.
    fn has_prompt(&self) -> bool {
        self.prompt
            || self
                .dialogs
                .iter()
                .any(|w| w.bounds.width < PROMPT_MAX_WIDTH)
    }
}

/// The password prompt is narrower than this; the dialogs are wider.
const PROMPT_MAX_WIDTH: f64 = 320.0;
/// The scope dialog and the review list are 540 wide; the app picker is
/// wider than this.
const DIALOG_MAX_WIDTH: f64 = 640.0;
/// The review list is at least this tall; the scope dialog is shorter.
const REVIEW_MIN_HEIGHT: f64 = 500.0;
/// The review list makes the scope dialog at least this much taller.
const REVIEW_GROWTH: f64 = 150.0;
/// What follows the password prompt takes a moment: the review list outlives
/// it until the grant is saved, and Screen Recording's file picker opens
/// after it. For this many observations after the prompt closes, the user is
/// still taken to be authenticating, so the tray of the step before does not
/// come back for that moment.
const AFTER_PROMPT_OBSERVATIONS: u8 = 12;
/// The + menu or the app picker closes a moment before the dialog for the
/// picked app opens. For this many observations after it closes, about half a
/// second, the user is still taken to be picking the app, so the tray does not
/// go back to the + button for that moment.
const AFTER_PICK_OBSERVATIONS: u8 = 4;
/// The OKs' column, from the right edge of the review list, and where its
/// first OK and the button under the items start, from its top and bottom.
const OK_COLUMN_FROM_RIGHT: (f64, f64) = (110.0, 10.0);
const OK_COLUMN_FROM_TOP: f64 = 215.0;
const OK_COLUMN_FROM_BOTTOM: f64 = 90.0;
/// After the first OK, the user is taken to have clicked them all after this
/// many observations, about 8 seconds: the count can miss a click.
const AFTER_FIRST_OK_OBSERVATIONS: u16 = 65;
/// A drop is taken to have failed after this many observations without a
/// grant or a password prompt, about 5 seconds.
const AFTER_DROP_OBSERVATIONS: u16 = 42;

/// Where the user picks the app: the + menu or the app picker.
#[derive(Debug, Clone, Copy)]
enum PickedIn {
    Menu(Rect),
    Picker(WindowInfo),
}

#[derive(Debug, Default)]
pub struct Progress {
    /// Before macOS 27.3: observations since the last drop, while it has not
    /// brought the grant.
    since_drop: Option<u16>,
    /// The dialog that offered the scope, and its height when it appeared.
    scope_dialog: Option<(u32, f64)>,
    /// Observations left before the prompt's dialog counts as the review
    /// again.
    after_prompt: u8,
    /// Observations left before a closed menu or picker counts as dismissed.
    after_pick: u8,
    /// Where the user last picked the app.
    picked_in: Option<PickedIn>,
    /// Clicks on the review list's OKs.
    oks: u32,
    /// Observations since the first of them.
    since_first_ok: u16,
    /// The user has gone from Privacy & Security on to the list.
    list_open: bool,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts the + menu or the app picker back into `scene` while the user is
    /// still taken to be picking from it. Once it closes, the tray stays
    /// where it was until the dialog for the picked app opens.
    pub fn hold(&self, scene: &mut Scene) {
        if self.after_pick == 0 {
            return;
        }
        match self.picked_in {
            Some(PickedIn::Menu(menu)) if scene.menu.is_none() => scene.menu = Some(menu),
            Some(PickedIn::Picker(picker)) if scene.picker().is_none() => {
                scene.dialogs.push(picker);
            }
            _ => {}
        }
    }

    /// The step the user is on, or `None` when the windows do not tell. The
    /// step is always one of [`steps`]`(pane, grant)`.
    pub fn current(&mut self, pane: Pane, grant: Grant, scene: &Scene) -> Option<Step> {
        let step = self.observe(pane, grant, scene)?;
        step.position_in(steps(pane, grant)).map(|_| step)
    }

    fn observe(&mut self, pane: Pane, grant: Grant, scene: &Scene) -> Option<Step> {
        if grant.is_done() {
            return None;
        }
        if pane.accepts_drop() {
            return Some(self.observe_drop(scene));
        }
        if scene.has_prompt() {
            self.after_prompt = AFTER_PROMPT_OBSERVATIONS;
            self.after_pick = 0;
            self.picked_in = None;
            return Some(Step::Authenticate);
        }
        let list = steps(pane, grant);
        if list.contains(&Step::RemoveApp) {
            return Some(Step::RemoveApp);
        }

        let Some(dialog) = scene.dialog() else {
            self.scope_dialog = None;
            self.forget_oks();
            let picking = match (scene.menu, scene.picker()) {
                (Some(menu), _) => Some(PickedIn::Menu(menu)),
                (None, Some(picker)) => Some(PickedIn::Picker(*picker)),
                (None, None) => None,
            };
            if picking.is_some() {
                self.picked_in = picking;
                self.after_pick = AFTER_PICK_OBSERVATIONS;
                self.after_prompt = 0;
                self.list_open = true;
            } else if self.after_prompt > 0 {
                self.after_prompt -= 1;
                return Some(Step::Authenticate);
            } else if self.after_pick > 0 {
                self.after_pick -= 1;
            } else {
                self.picked_in = None;
            }
            return Some(if let Some(picked_in) = self.picked_in {
                match picked_in {
                    PickedIn::Menu(_) => Step::PickApp,
                    PickedIn::Picker(_) => Step::LocateApp,
                }
            } else if list.contains(&Step::OpenList) && !self.is_list_open(scene) {
                Step::OpenList
            } else if list.contains(&Step::TurnOnApp) {
                Step::TurnOnApp
            } else {
                Step::AddApp
            });
        };
        self.after_pick = 0;
        self.picked_in = None;
        self.list_open = true;

        if self.after_prompt > 0 {
            self.after_prompt -= 1;
            return Some(Step::Authenticate);
        }
        let height = dialog.bounds.height;
        let first_height = match self.scope_dialog {
            Some((id, first)) if id == dialog.id => first,
            _ => {
                self.scope_dialog = Some((dialog.id, height));
                self.forget_oks();
                height
            }
        };
        let grew = height >= first_height + REVIEW_GROWTH;
        if !grew && height < REVIEW_MIN_HEIGHT {
            return Some(Step::ChooseScope);
        }
        Some(self.review(dialog.bounds, scene.click, pane.review_items()))
    }

    /// Whether the user has opened the list from Privacy & Security, judged
    /// by the last click in System Settings' window: a click in the page
    /// opens a list, one in the sidebar or on the back button leaves it.
    fn is_list_open(&mut self, scene: &Scene) -> bool {
        if let (Some(window), Some(click)) = (scene.window, scene.click) {
            if window.contains(click.at) {
                self.list_open = page(window).contains(click.at);
            }
        }
        self.list_open
    }

    /// Before macOS 27.3: the drag, then the password or Touch ID. A prompt
    /// means the list took the drop; if the grant still does not come, the
    /// user most likely cancelled, so the drag starts over without blame.
    fn observe_drop(&mut self, scene: &Scene) -> Step {
        let on_settings = |at| scene.window.is_some_and(|window| window.contains(at));
        if scene.dropped.is_some_and(on_settings) {
            self.since_drop = Some(0);
        }
        if scene.has_prompt() {
            self.since_drop = None;
            return Step::Authenticate;
        }
        match self.since_drop {
            Some(observed) => {
                let observed = observed.saturating_add(1);
                self.since_drop = Some(observed);
                if observed >= AFTER_DROP_OBSERVATIONS {
                    Step::ReplaceApp
                } else {
                    Step::DragApp
                }
            }
            None => Step::DragApp,
        }
    }

    /// The review list is up: OK on each item, then the button under them.
    fn review(&mut self, list: Rect, click: Option<Click>, items: u32) -> Step {
        if self.oks > 0 {
            self.since_first_ok = self.since_first_ok.saturating_add(1);
        }
        if let Some(click) = click.filter(|click| on_ok_column(list, click.at)) {
            self.oks += click.count;
        }
        if self.oks >= items || self.since_first_ok >= AFTER_FIRST_OK_OBSERVATIONS {
            Step::AllowOverride
        } else {
            Step::ConfirmReview
        }
    }

    fn forget_oks(&mut self) {
        self.oks = 0;
        self.since_first_ok = 0;
    }
}

/// Whether `at` is on the column of OKs of the review list `list`.
fn on_ok_column(list: Rect, at: Point) -> bool {
    let (left, right) = OK_COLUMN_FROM_RIGHT;
    (list.max_x() - left..=list.max_x() - right).contains(&at.x)
        && (list.y + OK_COLUMN_FROM_TOP..=list.max_y() - OK_COLUMN_FROM_BOTTOM).contains(&at.y)
}

/// Where the tray sits during a step: against the window the step is about,
/// on the side that leaves its controls in view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub target: Rect,
    pub edges: &'static [Edge],
    pub align: Align,
    /// The tray lies along the target, as wide as it.
    pub bar: bool,
    /// The side of the step's window the tray is on, when the target is not
    /// that window, so the tray's cue points at the window instead.
    pub beside: Option<Edge>,
    /// The tray has room for the app's tile under the instruction.
    pub tile: bool,
}

/// A tray that lies along a window is at least this wide, so its text fits,
/// and at most so wide.
pub const BAR_MIN_WIDTH: f64 = 220.0;
pub const BAR_MAX_WIDTH: f64 = 620.0;

/// The part of System Settings' window that shows the list, measured from
/// its right edge.
const CONTENT_WIDTH: f64 = 500.0;
/// The bar along the top of System Settings' window, with the back button.
const TITLE_BAR_HEIGHT: f64 = 52.0;
/// The strip along the bottom of System Settings' window where the + and −
/// buttons of a short list sit.
const FOOTER_HEIGHT: f64 = 80.0;

/// A pop-up menu's window reaches this far past the menu on each side, for
/// its shadow: 73 to 79 points as measured on macOS 27.3 RC (26C60).
const MENU_MARGIN: f64 = 75.0;

/// The part of System Settings' window right of the sidebar and under the
/// title bar.
fn page(window: Rect) -> Rect {
    let width = CONTENT_WIDTH.min(window.width);
    let top = TITLE_BAR_HEIGHT.min(window.height);
    Rect::new(
        window.max_x() - width,
        window.y + top,
        width,
        window.height - top,
    )
}

/// Where the tray sits during `step`. `None` means the tray should not show:
/// System Settings is off screen, or macOS's own password prompt is up, which
/// explains itself and which the tray would only cover.
pub fn anchor(step: Step, scene: &Scene) -> Option<Anchor> {
    let main = scene.window?;
    let dialog = scene.dialog().map(|w| w.bounds);
    // Under the list, as wide as it, next to the + and − buttons. Without
    // room below, beside the window level with its bottom, or above the
    // buttons, over the list's last rows.
    let width = CONTENT_WIDTH.min(main.width);
    let height = FOOTER_HEIGHT.min(main.height);
    let list = Rect::new(main.max_x() - width, main.max_y() - height, width, height);
    let footer = Anchor {
        target: list,
        edges: &[Edge::Below, Edge::Right, Edge::Left, Edge::Above],
        align: Align::Center,
        bar: true,
        beside: None,
        tile: true,
    };
    Some(match step {
        Step::Authenticate => return None,
        Step::OpenList | Step::TurnOnApp | Step::AddApp | Step::RemoveApp => footer,
        Step::PickApp => match scene.menu {
            None => footer,
            Some(window) => {
                let menu = window.inset(MENU_MARGIN);
                // Level with the bar of the step before, in the room the
                // menu leaves on its right, up to the list's right edge.
                let start = menu.max_x() + GAP;
                let end = list.max_x();
                if end - start >= BAR_MIN_WIDTH {
                    Anchor {
                        target: Rect::new(start, list.y, end - start, list.height),
                        edges: &[Edge::Below, Edge::Above],
                        align: Align::End,
                        bar: true,
                        beside: Some(Edge::Right),
                        tile: true,
                    }
                } else {
                    Anchor {
                        target: menu,
                        edges: &[Edge::Right, Edge::Left, Edge::Below],
                        align: Align::End,
                        bar: false,
                        beside: None,
                        tile: true,
                    }
                }
            }
        },
        // Under the dialog, as wide as it, right below its buttons.
        Step::ChooseScope => Anchor {
            target: dialog.unwrap_or(main),
            edges: &[Edge::Below, Edge::Above, Edge::Right],
            align: Align::Start,
            bar: true,
            beside: None,
            tile: true,
        },
        // Beside the picker, level with its top, clear of its list.
        Step::LocateApp => Anchor {
            target: scene.picker().map_or(main, |w| w.bounds),
            edges: &[Edge::Right, Edge::Left, Edge::Below],
            align: Align::Start,
            bar: false,
            beside: None,
            tile: true,
        },
        // Beside the review list, level with its bottom and the button there.
        Step::AllowOverride => Anchor {
            target: dialog.unwrap_or(main),
            edges: &[Edge::Right, Edge::Left, Edge::Below],
            align: Align::End,
            bar: false,
            beside: None,
            tile: true,
        },
        // Above the list of permissions, as wide as it. The list fills
        // most of the screen's height, so the room above it holds the
        // instruction but not the app's tile.
        Step::ConfirmReview => Anchor {
            target: dialog.unwrap_or(main),
            edges: &[Edge::Above, Edge::Left, Edge::Right],
            align: Align::Center,
            bar: true,
            beside: None,
            tile: false,
        },
        // Right under the window, as wide as the list, so the app drags
        // straight up into it. Without room below, over the list's last
        // rows, which keeps the list above it.
        Step::DragApp | Step::ReplaceApp => Anchor {
            target: list,
            edges: &[Edge::Below, Edge::Above],
            align: Align::Center,
            bar: true,
            beside: None,
            tile: true,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    fn dialog(id: u32, width: f64, height: f64) -> WindowInfo {
        WindowInfo {
            id,
            layer: 0,
            bounds: Rect::new(460.0, 166.0, width, height),
        }
    }

    fn scene(menu_open: bool, dialogs: &[WindowInfo]) -> Scene {
        Scene {
            menu: menu_open.then(|| Rect::new(539.0, 694.0, 311.0, 243.0)),
            dialogs: dialogs.to_vec(),
            ..Scene::default()
        }
    }

    fn within(window: Rect, mut scene: Scene) -> Scene {
        scene.window = Some(window);
        scene
    }

    fn click(mut scene: Scene, x: f64, y: f64) -> Scene {
        scene.click = Some(Click {
            count: 1,
            at: Point { x, y },
        });
        scene
    }

    const PANE: Pane = Pane::ProtectionOverride;

    /// The second recorded run, frame by frame.
    #[test]
    fn follows_a_recorded_grant() {
        let mut progress = Progress::new();
        let mut at = |scene: Scene| progress.current(PANE, Grant::Missing, &scene);

        assert_eq!(at(scene(false, &[])), Some(Step::AddApp));
        assert_eq!(at(scene(true, &[])), Some(Step::PickApp));
        // The menu closes a moment before the dialog opens.
        assert_eq!(at(scene(false, &[])), Some(Step::PickApp));
        assert_eq!(
            at(scene(false, &[dialog(536, 540.0, 338.0)])),
            Some(Step::ChooseScope)
        );
        assert_eq!(
            at(scene(false, &[dialog(536, 540.0, 712.0)])),
            Some(Step::ConfirmReview)
        );
        assert_eq!(
            at(scene(
                false,
                &[dialog(536, 540.0, 712.0), dialog(543, 260.0, 337.0)]
            )),
            Some(Step::Authenticate)
        );
    }

    /// Full Disk Access on macOS 27.3, with the frames measured on a laptop.
    #[test]
    fn follows_full_disk_access() {
        let window = Rect::new(509.0, 106.0, 740.0, 625.0);
        let mut progress = Progress::new();
        let mut at = |scene: Scene| {
            progress.current(
                Pane::ReviewedFullDiskAccess,
                Grant::Missing,
                &within(window, scene),
            )
        };

        // The link stopped at Privacy & Security. A click in the sidebar or
        // outside the window does not open the list; one on its row does.
        assert_eq!(at(scene(false, &[])), Some(Step::OpenList));
        for (x, y) in [(600.0, 356.0), (100.0, 300.0)] {
            assert_eq!(at(click(scene(false, &[]), x, y)), Some(Step::OpenList));
        }
        assert_eq!(
            at(click(scene(false, &[]), 850.0, 302.0)),
            Some(Step::AddApp)
        );
        assert_eq!(at(scene(false, &[])), Some(Step::AddApp));
        // The back button returns to Privacy & Security.
        assert_eq!(
            at(click(scene(false, &[]), 767.0, 132.0)),
            Some(Step::OpenList)
        );

        assert_eq!(
            at(scene(false, &[dialog(1, 892.0, 448.0)])),
            Some(Step::LocateApp)
        );
        assert_eq!(
            at(scene(false, &[dialog(2, 540.0, 320.0)])),
            Some(Step::ChooseScope)
        );
        let review = dialog(2, 540.0, 769.0);
        let ok_x = review.bounds.max_x() - 56.0;
        for (top, step) in [
            (245.0, Step::ConfirmReview),
            (562.0, Step::ConfirmReview),
            (646.0, Step::AllowOverride),
        ] {
            let ok = click(scene(false, &[review]), ok_x, review.bounds.y + top);
            assert_eq!(at(ok), Some(step));
        }
        assert_eq!(at(touch_id()), Some(Step::Authenticate));
    }

    /// Screen Recording on macOS 27.3: the switch, or the + button, which asks
    /// for the password before the file picker. That takes a moment to open.
    #[test]
    fn follows_screen_recording() {
        let mut progress = Progress::new();
        let mut at =
            |scene: Scene| progress.current(Pane::RequestedScreenRecording, Grant::Missing, &scene);

        assert_eq!(at(scene(false, &[])), Some(Step::TurnOnApp));
        assert_eq!(at(touch_id()), Some(Step::Authenticate));
        assert_eq!(at(scene(false, &[])), Some(Step::Authenticate));
        assert_eq!(
            at(scene(false, &[dialog(1, 892.0, 448.0)])),
            Some(Step::LocateApp)
        );

        // A cancelled prompt leads back to the switch.
        at(touch_id());
        for _ in 0..AFTER_PROMPT_OBSERVATIONS {
            assert_eq!(at(scene(false, &[])), Some(Step::Authenticate));
        }
        assert_eq!(at(scene(false, &[])), Some(Step::TurnOnApp));
    }

    /// A menu closed without a pick leaves the user on the + button again,
    /// after the moment in which the dialog would have opened.
    #[test]
    fn a_dismissed_menu_goes_back_to_the_button() {
        let mut progress = Progress::new();
        let mut at = |scene: Scene| progress.current(PANE, Grant::Missing, &scene);

        assert_eq!(at(scene(true, &[])), Some(Step::PickApp));
        for _ in 0..AFTER_PICK_OBSERVATIONS {
            assert_eq!(at(scene(false, &[])), Some(Step::PickApp));
        }
        assert_eq!(at(scene(false, &[])), Some(Step::AddApp));
    }

    /// Until the dialog opens, the tray stays beside the menu or the picker
    /// that closed.
    #[test]
    fn the_tray_stays_where_the_app_was_picked() {
        for (open, step) in [
            (scene(true, &[]), Step::PickApp),
            (scene(false, &[dialog(540, 894.0, 448.0)]), Step::LocateApp),
        ] {
            let mut progress = Progress::new();
            let held = |progress: &Progress| {
                let mut scene = scene(false, &[]);
                progress.hold(&mut scene);
                scene
            };
            progress.current(PANE, Grant::Missing, &open);
            assert_eq!(
                progress.current(PANE, Grant::Missing, &scene(false, &[])),
                Some(step)
            );
            assert_eq!(held(&progress), open);

            let scope = scene(false, &[dialog(536, 540.0, 338.0)]);
            assert_eq!(
                progress.current(PANE, Grant::Missing, &scope),
                Some(Step::ChooseScope)
            );
            assert_eq!(held(&progress), scene(false, &[]));
        }
    }

    /// The review list stays a moment after the password prompt closes: the
    /// tray must not show the review again for that moment.
    #[test]
    fn the_review_does_not_come_back_after_the_prompt() {
        let mut progress = Progress::new();
        let mut at = |scene: Scene| progress.current(PANE, Grant::Missing, &scene);
        let review = dialog(536, 540.0, 712.0);
        let prompt = dialog(543, 260.0, 337.0);

        assert_eq!(at(scene(false, &[review])), Some(Step::ConfirmReview));
        assert_eq!(
            at(scene(false, &[review, prompt])),
            Some(Step::Authenticate)
        );
        for _ in 0..AFTER_PROMPT_OBSERVATIONS {
            assert_eq!(at(scene(false, &[review])), Some(Step::Authenticate));
        }
        // A prompt cancelled long ago leaves the user on the review.
        assert_eq!(at(scene(false, &[review])), Some(Step::ConfirmReview));
    }

    /// "Choose App…" opens an app picker: the user finds the app there, and
    /// it is not the scope dialog.
    #[test]
    fn the_app_picker_is_not_the_scope_dialog() {
        let mut progress = Progress::new();
        let picker = scene(false, &[dialog(540, 744.0, 372.0)]);
        assert_eq!(
            progress.current(PANE, Grant::Missing, &picker),
            Some(Step::LocateApp)
        );
        let main = Rect::new(285.0, 120.0, 740.0, 625.0);
        let beside = anchor(Step::LocateApp, &within(main, picker.clone())).unwrap();
        assert_eq!(beside.target, picker.dialogs[0].bounds);
    }

    /// Clicks on the OKs move the user on to the button under them; clicks
    /// elsewhere do not.
    #[test]
    fn counts_the_oks_of_the_review() {
        let mut progress = Progress::new();
        let review = dialog(536, 540.0, 712.0);
        let mut at = |scene: Scene| progress.current(PANE, Grant::Missing, &scene);
        let ok_x = review.bounds.max_x() - 54.0;

        assert_eq!(at(scene(false, &[review])), Some(Step::ConfirmReview));
        // The item's text, and the button under the items.
        assert_eq!(
            at(click(scene(false, &[review]), 520.0, 450.0)),
            Some(Step::ConfirmReview)
        );
        assert_eq!(
            at(click(
                scene(false, &[review]),
                ok_x,
                review.bounds.max_y() - 30.0
            )),
            Some(Step::ConfirmReview)
        );
        let items = PANE.review_items();
        for item in 0..items {
            let y = review.bounds.y + 247.0 + f64::from(item) * 70.0;
            let step = at(click(scene(false, &[review]), ok_x, y));
            let expected = if item + 1 < items {
                Step::ConfirmReview
            } else {
                Step::AllowOverride
            };
            assert_eq!(step, Some(expected), "after OK {}", item + 1);
        }
    }

    /// A missed click does not leave the user on the OKs for good.
    #[test]
    fn the_button_shows_a_while_after_the_first_ok() {
        let mut progress = Progress::new();
        let review = dialog(536, 540.0, 712.0);
        let ok = click(
            scene(false, &[review]),
            review.bounds.max_x() - 54.0,
            review.bounds.y + 247.0,
        );
        assert_eq!(
            progress.current(PANE, Grant::Missing, &ok),
            Some(Step::ConfirmReview)
        );
        let mut step = None;
        for _ in 0..AFTER_FIRST_OK_OBSERVATIONS {
            step = progress.current(PANE, Grant::Missing, &scene(false, &[review]));
        }
        assert_eq!(step, Some(Step::AllowOverride));
    }

    /// Touch ID belongs to an authentication agent, not to System Settings.
    #[test]
    fn an_agent_prompt_is_authentication() {
        let mut progress = Progress::new();
        let mut touch_id = scene(false, &[dialog(536, 540.0, 712.0)]);
        touch_id.prompt = true;
        assert_eq!(
            progress.current(PANE, Grant::Missing, &touch_id),
            Some(Step::Authenticate)
        );
    }

    #[test]
    fn anchors_follow_the_window_of_the_step() {
        let main = Rect::new(285.0, 120.0, 740.0, 625.0);
        let scope = dialog(536, 540.0, 338.0);
        let prompt = dialog(543, 260.0, 337.0);

        let add = anchor(Step::AddApp, &within(main, scene(false, &[]))).unwrap();
        assert_eq!(add.target, Rect::new(525.0, 665.0, 500.0, 80.0));
        assert_eq!(add.edges[0], Edge::Below);

        // A menu too close to the list's right edge leaves no room for a
        // tray along the list, so the tray goes beside the menu.
        let mut near_edge = scene(false, &[]);
        near_edge.menu = Some(Rect::new(700.0, 694.0, 311.0, 243.0));
        let pick = anchor(Step::PickApp, &within(main, near_edge)).unwrap();
        assert_eq!(pick.target, Rect::new(775.0, 769.0, 161.0, 93.0));
        assert!(!pick.bar);

        // As recorded: the tray fills the room right of the menu, under the
        // list.
        let window = Rect::new(328.0, 111.0, 740.0, 625.0);
        let mut menu = scene(false, &[]);
        menu.menu = Some(Rect::new(507.0, 661.0, 311.0, 243.0));
        let beside = anchor(Step::PickApp, &within(window, menu)).unwrap();
        // The menu's window reaches 75 points past the menu, for its shadow.
        assert_eq!(beside.target, Rect::new(755.0, 656.0, 313.0, 80.0));
        assert_eq!(
            (beside.edges[0], beside.align, beside.bar),
            (Edge::Below, Align::End, true)
        );
        // Under the list, but right of the menu: the cue points at the menu.
        assert_eq!(beside.beside, Some(Edge::Right));

        // Above the tall review list, as wide as it, without the app's tile.
        let review = dialog(536, 540.0, 786.0);
        let confirm = anchor(Step::ConfirmReview, &within(main, scene(false, &[review]))).unwrap();
        assert_eq!(confirm.target, review.bounds);
        assert_eq!(
            (confirm.edges[0], confirm.align, confirm.bar, confirm.tile),
            (Edge::Above, Align::Center, true, false)
        );
        assert!(add.tile);

        // The prompt is not the dialog the scope step is about.
        let choose = anchor(
            Step::ChooseScope,
            &within(main, scene(false, &[scope, prompt])),
        )
        .unwrap();
        assert_eq!(choose.target, scope.bounds);
        assert_eq!((choose.edges[0], choose.align), (Edge::Below, Align::Start));
        assert!(add.bar && choose.bar);

        assert_eq!(
            anchor(
                Step::Authenticate,
                &within(main, scene(false, &[scope, prompt]))
            ),
            None
        );
    }

    #[test]
    fn a_review_list_seen_first_is_still_the_review() {
        let mut progress = Progress::new();
        let step = progress.current(
            PANE,
            Grant::Missing,
            &scene(false, &[dialog(504, 540.0, 785.0)]),
        );
        assert_eq!(step, Some(Step::ConfirmReview));
    }

    #[test]
    fn a_new_dialog_starts_at_the_scope() {
        let mut progress = Progress::new();
        progress.current(
            PANE,
            Grant::Missing,
            &scene(false, &[dialog(1, 540.0, 338.0)]),
        );
        let step = progress.current(
            PANE,
            Grant::Missing,
            &scene(false, &[dialog(2, 540.0, 400.0)]),
        );
        assert_eq!(step, Some(Step::ChooseScope));
    }

    #[test]
    fn partial_grant_starts_by_removing_the_app() {
        let mut progress = Progress::new();
        assert_eq!(
            progress.current(PANE, Grant::Partial, &scene(true, &[])),
            Some(Step::RemoveApp)
        );
        assert_eq!(
            progress.current(
                PANE,
                Grant::Partial,
                &scene(false, &[dialog(9, 260.0, 337.0)])
            ),
            Some(Step::Authenticate)
        );
    }

    #[test]
    fn no_step_once_granted() {
        let mut progress = Progress::new();
        assert_eq!(
            progress.current(PANE, Grant::Granted, &scene(true, &[])),
            None
        );
        assert_eq!(
            progress.current(Pane::Accessibility, Grant::Granted, &scene(false, &[])),
            None
        );
    }

    /// A window took the app at `x`, `y`, with System Settings on screen.
    fn dropped_at(x: f64, y: f64) -> Scene {
        let main = Rect::new(285.0, 120.0, 715.0, 600.0);
        Scene {
            dropped: Some(Point { x, y }),
            ..within(main, Scene::default())
        }
    }

    fn dropped() -> Scene {
        dropped_at(700.0, 400.0)
    }

    fn touch_id() -> Scene {
        Scene {
            prompt: true,
            ..Scene::default()
        }
    }

    /// Before macOS 27.3: the drag, then the prompt.
    #[test]
    fn older_lists_follow_the_drag_and_the_prompt() {
        for pane in [Pane::Accessibility, Pane::DeviceControl] {
            let mut progress = Progress::new();
            let mut at = |scene: &Scene| progress.current(pane, Grant::Missing, scene);
            assert_eq!(at(&Scene::default()), Some(Step::DragApp));
            assert_eq!(at(&dropped()), Some(Step::DragApp));
            assert_eq!(at(&touch_id()), Some(Step::Authenticate));
            assert_eq!(
                at(&scene(false, &[dialog(7, 260.0, 337.0)])),
                Some(Step::Authenticate)
            );
        }
    }

    /// A drop that brings neither a prompt nor the grant points to an old
    /// entry in the way, until the next drop.
    #[test]
    fn a_drop_without_a_grant_asks_to_replace_the_entry() {
        let mut progress = Progress::new();
        let mut at = |scene: &Scene| progress.current(Pane::DeviceControl, Grant::Missing, scene);

        // Without a drop, waiting never turns into a failure.
        for _ in 0..AFTER_DROP_OBSERVATIONS * 2 {
            assert_eq!(at(&Scene::default()), Some(Step::DragApp));
        }

        assert_eq!(at(&dropped()), Some(Step::DragApp));
        for _ in 1..AFTER_DROP_OBSERVATIONS - 1 {
            assert_eq!(at(&Scene::default()), Some(Step::DragApp));
        }
        assert_eq!(at(&Scene::default()), Some(Step::ReplaceApp));
        assert_eq!(at(&Scene::default()), Some(Step::ReplaceApp));

        // The next drop starts the wait again.
        assert_eq!(at(&dropped()), Some(Step::DragApp));
    }

    /// The desktop or another app's window can take the app too. That says
    /// nothing about the list, so the user is not sent to replace an entry.
    #[test]
    fn a_drop_outside_system_settings_does_not_count() {
        let mut progress = Progress::new();
        let mut at = |scene: &Scene| progress.current(Pane::DeviceControl, Grant::Missing, scene);

        at(&dropped_at(100.0, 400.0));
        for _ in 0..AFTER_DROP_OBSERVATIONS * 2 {
            assert_eq!(at(&Scene::default()), Some(Step::DragApp));
        }
    }

    /// A prompt shows the list took the drop: neither a slow password nor a
    /// cancelled one counts as a failed drop.
    #[test]
    fn a_prompt_answers_the_drop() {
        let mut progress = Progress::new();
        let mut at = |scene: &Scene| progress.current(Pane::Accessibility, Grant::Missing, scene);
        at(&dropped());
        for _ in 0..AFTER_DROP_OBSERVATIONS * 2 {
            assert_eq!(at(&touch_id()), Some(Step::Authenticate));
        }
        for _ in 0..AFTER_DROP_OBSERVATIONS * 2 {
            assert_eq!(at(&Scene::default()), Some(Step::DragApp));
        }
    }

    /// The tray lies right under the window, as wide as the list; it is
    /// hidden while macOS asks for the password.
    #[test]
    fn the_tray_lies_under_the_list() {
        let main = Rect::new(285.0, 120.0, 715.0, 600.0);
        for step in [Step::DragApp, Step::ReplaceApp] {
            let tray = anchor(step, &within(main, Scene::default())).unwrap();
            assert_eq!(tray.target, Rect::new(500.0, 640.0, 500.0, 80.0));
            assert_eq!(tray.edges, &[Edge::Below, Edge::Above]);
            assert!(tray.bar);
            assert_eq!(anchor(step, &Scene::default()), None);
        }
        assert_eq!(anchor(Step::Authenticate, &within(main, touch_id())), None);
    }
}
