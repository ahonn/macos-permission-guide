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
//! Before macOS 27.3 the user drags the app from the tray into the list, and
//! macOS asks for the password or Touch ID. The tray reports each drop that a
//! window took. A drop that brings no grant points to an old entry for the
//! app in the list, which the user must remove first.

use crate::{
    geometry::{Point, Rect},
    grant::Grant,
    layout::{Align, Edge, GAP},
    pane::Pane,
    snapshot::WindowInfo,
    steps::{steps, Step},
};

/// What System Settings shows besides its main window.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// The pop-up menu of System Settings or of its pane, if one is open.
    pub menu: Option<Rect>,
    /// System Settings' other content windows: dialogs and the password
    /// prompt.
    pub dialogs: Vec<WindowInfo>,
    /// A window of macOS's authentication agents is up: Touch ID or a
    /// password prompt that System Settings does not own.
    pub prompt: bool,
    /// Before macOS 27.3: a window took the app the user dragged from the
    /// tray since the last scene.
    pub dropped: bool,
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

    /// The app picker that "Choose App…" opens, if it is up.
    fn picker(&self) -> Option<Rect> {
        self.dialogs
            .iter()
            .find(|w| w.bounds.width > DIALOG_MAX_WIDTH)
            .map(|w| w.bounds)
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
/// The review list outlives the password prompt by a moment, before the
/// grant is saved. For this many observations after the prompt closes, the
/// user is still taken to be authenticating, so the review's card does not
/// come back for that moment.
const AFTER_PROMPT_OBSERVATIONS: u8 = 12;
/// The review list has this many items, each with its own OK.
const REVIEW_ITEMS: u32 = 5;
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
    /// Clicks on the review list's OKs.
    oks: u32,
    /// Observations since the first of them.
    since_first_ok: u16,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    /// The step the user is on, or `None` when the windows do not tell. The
    /// step is always one of [`steps`]`(pane, grant)`.
    pub fn current(&mut self, pane: Pane, grant: Grant, scene: &Scene) -> Option<Step> {
        let step = self.observe(pane, grant, scene)?;
        steps(pane, grant)
            .contains(&step.listed_as())
            .then_some(step)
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
            return Some(Step::Authenticate);
        }
        if grant == Grant::Partial {
            return Some(Step::RemoveApp);
        }

        let Some(dialog) = scene.dialog() else {
            self.scope_dialog = None;
            self.after_prompt = 0;
            self.forget_oks();
            return Some(if scene.menu.is_some() {
                Step::PickApp
            } else if scene.picker().is_some() {
                Step::LocateApp
            } else {
                Step::AddApp
            });
        };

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
        Some(self.review(dialog.bounds, scene.click))
    }

    /// Before macOS 27.3: the drag, then the password or Touch ID. A prompt
    /// means the list took the drop; if the grant still does not come, the
    /// user most likely cancelled, so the drag starts over without blame.
    fn observe_drop(&mut self, scene: &Scene) -> Step {
        if scene.dropped {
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
    fn review(&mut self, list: Rect, click: Option<Click>) -> Step {
        if self.oks > 0 {
            self.since_first_ok = self.since_first_ok.saturating_add(1);
        }
        if let Some(click) = click.filter(|click| on_ok_column(list, click.at)) {
            self.oks += click.count;
        }
        if self.oks >= REVIEW_ITEMS || self.since_first_ok >= AFTER_FIRST_OK_OBSERVATIONS {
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

/// Where the card sits during a step: against the window the step is about,
/// on the side that leaves its controls in view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub target: Rect,
    pub edges: &'static [Edge],
    pub align: Align,
    /// The card lies along the target as a bar as wide as it.
    pub bar: bool,
    /// Where the card's arrow ends: just short of the control to click.
    pub aim: Option<Point>,
}

/// A bar is at least this wide, so its text fits, and at most so wide.
pub const BAR_MIN_WIDTH: f64 = 220.0;
pub const BAR_MAX_WIDTH: f64 = 620.0;

/// The part of System Settings' window that shows the list, measured from
/// its right edge.
const CONTENT_WIDTH: f64 = 500.0;
/// The strip along the bottom of System Settings' window where the + and −
/// buttons of a short list sit.
const FOOTER_HEIGHT: f64 = 80.0;

// Where the controls to click sit. Only window frames can be read, so the
// arrow aims at these offsets. Measured on macOS 27.3 RC (26C60) in English,
// through the Accessibility API and on screenshots of a recorded grant.
/// The middle of the + and − buttons, from the right and the bottom of the
/// window.
const PLUS_FROM_RIGHT: f64 = 476.0;
const MINUS_FROM_RIGHT: f64 = 451.0;
const LIST_BUTTONS_FROM_BOTTOM: f64 = 12.0;
/// A pop-up menu's window reaches this far past the menu on each side, for
/// its shadow: 73 to 79 points as measured.
const MENU_MARGIN: f64 = 75.0;
/// The first app under Recently Requested, from the top of the menu's
/// window. The app asked last, so most likely ours, comes first.
const MENU_FIRST_APP_FROM_TOP: f64 = 154.0;
/// "Override System Protections", from the bottom left of its dialog.
const OVERRIDE_X: f64 = 120.0;
const OVERRIDE_FROM_BOTTOM: f64 = 30.0;

/// Where the card sits during `step`, with `main` the frame of System
/// Settings' window if it is on screen. `None` means the card should not
/// show: macOS's own password prompt explains itself, and the card would only
/// cover it.
pub fn anchor(step: Step, scene: &Scene, main: Option<Rect>) -> Option<Anchor> {
    let main = main?;
    let dialog = scene.dialog().map(|w| w.bounds);
    // Under the list, as wide as it, next to the + and − buttons. Without
    // room below, beside the window level with its bottom, or above the
    // buttons, over the list's last rows.
    let width = CONTENT_WIDTH.min(main.width);
    let height = FOOTER_HEIGHT.min(main.height);
    let list = Rect::new(main.max_x() - width, main.max_y() - height, width, height);
    let footer = |from_right: Option<f64>| Anchor {
        target: list,
        edges: &[Edge::Below, Edge::Right, Edge::Left, Edge::Above],
        align: Align::Center,
        bar: true,
        aim: from_right.map(|from_right| Point {
            x: main.max_x() - from_right,
            y: main.max_y() - LIST_BUTTONS_FROM_BOTTOM,
        }),
    };
    Some(match step {
        Step::Authenticate => return None,
        Step::AddApp => footer(Some(PLUS_FROM_RIGHT)),
        Step::RemoveApp => footer(Some(MINUS_FROM_RIGHT)),
        Step::PickApp => match scene.menu {
            None => footer(Some(PLUS_FROM_RIGHT)),
            Some(window) => {
                let menu = window.inset(MENU_MARGIN);
                let aim = Some(Point {
                    x: menu.max_x(),
                    y: window.y + MENU_FIRST_APP_FROM_TOP,
                });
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
                        aim,
                    }
                } else {
                    Anchor {
                        target: menu,
                        edges: &[Edge::Right, Edge::Left, Edge::Below],
                        align: Align::End,
                        bar: false,
                        aim,
                    }
                }
            }
        },
        // Under the dialog, next to its buttons on the left.
        Step::ChooseScope => Anchor {
            target: dialog.unwrap_or(main),
            edges: &[Edge::Below, Edge::Above, Edge::Right],
            align: Align::Start,
            bar: true,
            aim: dialog.map(|dialog| Point {
                x: dialog.x + OVERRIDE_X,
                y: dialog.max_y() - OVERRIDE_FROM_BOTTOM,
            }),
        },
        // Beside the picker, level with its top, clear of its list.
        Step::LocateApp => Anchor {
            target: scene.picker().unwrap_or(main),
            edges: &[Edge::Right, Edge::Left, Edge::Below],
            align: Align::Start,
            bar: false,
            aim: None,
        },
        // Beside the review list, level with its bottom and the button there.
        Step::AllowOverride => Anchor {
            target: dialog.unwrap_or(main),
            edges: &[Edge::Right, Edge::Left, Edge::Below],
            align: Align::End,
            bar: false,
            aim: None,
        },
        // Beside the list of permissions, level with its top.
        Step::ConfirmReview => Anchor {
            target: dialog.unwrap_or(main),
            edges: &[Edge::Right, Edge::Left, Edge::Below],
            align: Align::Start,
            bar: false,
            // Several OKs and the button under them: no one place to point.
            aim: None,
        },
        // The tray: right under the window, as wide as the list, so the app
        // drags straight up into it. Without room below, over the list's
        // last rows, which keeps the list above it.
        Step::DragApp | Step::ReplaceApp => Anchor {
            target: list,
            edges: &[Edge::Below, Edge::Above],
            align: Align::Center,
            bar: true,
            aim: None,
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
        assert_eq!(at(scene(false, &[])), Some(Step::AddApp));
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

    /// The review list stays a moment after the password prompt closes: the
    /// card must not show the review again for that moment.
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
        let beside = anchor(Step::LocateApp, &picker, Some(main)).unwrap();
        assert_eq!(beside.target, picker.dialogs[0].bounds);
        assert_eq!(beside.aim, None);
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
        for item in 0..REVIEW_ITEMS {
            let y = review.bounds.y + 247.0 + f64::from(item) * 70.0;
            let step = at(click(scene(false, &[review]), ok_x, y));
            let expected = if item + 1 < REVIEW_ITEMS {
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

        let add = anchor(Step::AddApp, &scene(false, &[]), Some(main)).unwrap();
        assert_eq!(add.target, Rect::new(525.0, 665.0, 500.0, 80.0));
        assert_eq!(add.aim, Some(Point { x: 549.0, y: 733.0 }));
        assert_eq!(add.edges[0], Edge::Below);

        // A menu too close to the list's right edge leaves no room for a bar,
        // so a card goes beside the menu.
        let mut near_edge = scene(false, &[]);
        near_edge.menu = Some(Rect::new(700.0, 694.0, 311.0, 243.0));
        let pick = anchor(Step::PickApp, &near_edge, Some(main)).unwrap();
        assert_eq!(pick.target, Rect::new(775.0, 769.0, 161.0, 93.0));
        assert!(!pick.bar);

        // As recorded: the bar fills the room right of the menu, under the list.
        let window = Rect::new(328.0, 111.0, 740.0, 625.0);
        let mut menu = scene(false, &[]);
        menu.menu = Some(Rect::new(507.0, 661.0, 311.0, 243.0));
        let beside = anchor(Step::PickApp, &menu, Some(window)).unwrap();
        // The menu's window reaches 75 points past the menu, for its shadow.
        assert_eq!(beside.target, Rect::new(755.0, 656.0, 313.0, 80.0));
        assert_eq!(beside.aim, Some(Point { x: 743.0, y: 815.0 }));
        assert_eq!(
            (beside.edges[0], beside.align, beside.bar),
            (Edge::Below, Align::End, true)
        );

        // The prompt is not the dialog the scope step is about.
        let choose = anchor(
            Step::ChooseScope,
            &scene(false, &[scope, prompt]),
            Some(main),
        )
        .unwrap();
        assert_eq!(choose.target, scope.bounds);
        assert_eq!((choose.edges[0], choose.align), (Edge::Below, Align::Start));
        assert!(add.bar && choose.bar);

        assert_eq!(
            anchor(
                Step::Authenticate,
                &scene(false, &[scope, prompt]),
                Some(main)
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

    fn dropped() -> Scene {
        Scene {
            dropped: true,
            ..Scene::default()
        }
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

    /// The tray lies right under the window, as wide as the list, with no
    /// arrow; it is hidden while macOS asks for the password.
    #[test]
    fn the_tray_lies_under_the_list() {
        let main = Rect::new(285.0, 120.0, 715.0, 600.0);
        for step in [Step::DragApp, Step::ReplaceApp] {
            let tray = anchor(step, &Scene::default(), Some(main)).unwrap();
            assert_eq!(tray.target, Rect::new(500.0, 640.0, 500.0, 80.0));
            assert_eq!(tray.edges, &[Edge::Below, Edge::Above]);
            assert!(tray.bar);
            assert_eq!(tray.aim, None);
            assert_eq!(anchor(step, &Scene::default(), None), None);
        }
        assert_eq!(anchor(Step::Authenticate, &touch_id(), Some(main)), None);
    }
}
