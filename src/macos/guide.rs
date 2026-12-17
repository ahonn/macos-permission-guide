//! Runs the guide: follows System Settings, shows the steps, and reports when
//! the grant changes.

use std::{
    cell::{Cell, RefCell},
    ptr::NonNull,
    rc::{Rc, Weak},
};

use block2::RcBlock;
use objc2::{rc::Retained, MainThreadMarker};
use objc2_foundation::NSTimer;

use super::{
    card::{Card, CardContent, Cue, ListContent, StepContent},
    labels,
    pointer::Pointer,
    settings,
    tray::{Tray, TrayApp, TrayContent},
    windows,
};
use crate::{
    geometry::{Point, Rect},
    grant::Grant,
    layout,
    pane::Pane,
    progress::{anchor, Anchor, Progress, Scene, BAR_MAX_WIDTH, BAR_MIN_WIDTH},
    snapshot::{SettingsState, SettingsWindows},
    steps::{steps, Step},
    text::{unquote, Labels},
};

/// How often the card follows System Settings' windows.
const TICK_SECONDS: f64 = 0.12;
/// The grant check talks to the TCC daemon, so it runs every few ticks.
const GRANT_EVERY_TICKS: u32 = 4;
/// The guide closes when System Settings has not shown for this many ticks,
/// about 10 seconds: it never opened.
const IDLE_TICKS: u32 = 84;

/// The host's text. `{KEY}` in any of it becomes System Settings' label for
/// that key; see [`crate::text`].
pub struct GuideStrings {
    /// Heads the list of all steps, shown when the current step is unknown.
    pub title: String,
    /// The instruction for a step.
    pub step: Box<dyn Fn(Step) -> String>,
    /// Why the host needs what a step grants, shown under its instruction.
    pub reason: Box<dyn Fn(Step) -> Option<String>>,
    /// Shown when the host reports [`Grant::Partial`].
    pub partial: String,
    /// Names the tray's close button for VoiceOver.
    pub close: String,
}

pub struct GuideSpec {
    pub pane: Pane,
    /// Called on the main thread about twice a second.
    pub is_granted: Box<dyn Fn() -> Grant>,
    pub strings: GuideStrings,
}

/// What the guide tells its host. Both are called on the main thread, after
/// the guide has updated itself, so the host may close the guide from them.
pub trait GuideEvents {
    /// The grant changed. The guide has closed itself when
    /// [`Grant::is_done`] is true.
    fn on_grant(&self, _grant: Grant) {}
    /// System Settings quit after showing a window, or it did not show for
    /// a while. The guide has closed itself.
    fn on_settings_closed(&self) {}
    /// The user closed the tray. The guide has closed itself.
    fn on_dismissed(&self) {}
    /// The card moved on to `step`.
    fn on_step(&self, _step: Step) {}
}

/// A running guide. Dropping it closes the card.
///
/// It lives on the main thread. A Tauri host can keep it in
/// `objc2::MainThreadBound` to store it in managed state.
pub struct PermissionGuide {
    inner: Rc<Inner>,
}

struct Inner {
    mtm: MainThreadMarker,
    spec: GuideSpec,
    events: Box<dyn GuideEvents>,
    labels: Labels,
    card: RefCell<Card>,
    /// Takes the card's place before macOS 27.3, where the user drags the
    /// app into the list.
    tray: RefCell<Option<Tray>>,
    pointer: RefCell<Pointer>,
    /// The step changed, so its arrow draws itself in when next shown.
    fresh_arrow: Cell<bool>,
    state: RefCell<TickState>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    closed: Cell<bool>,
}

struct TickState {
    windows: SettingsWindows,
    clicks: windows::Clicks,
    progress: Progress,
    grant: Option<Grant>,
    /// What the card shows: the grant and the step it marks.
    rendered: Option<Rendered>,
    ticks: u32,
    saw_settings: bool,
    /// Ticks in a row without System Settings on screen.
    idle: u32,
}

/// What the card shows: the grant, the step it is on, and the width of the
/// bar it is drawn as, in whole points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rendered {
    grant: Grant,
    step: Option<Step>,
    bar_width: Option<i64>,
}

enum Event {
    Grant(Grant),
    SettingsClosed,
    Dismissed,
    Step(Step),
}

impl PermissionGuide {
    /// Starts following System Settings. It does not open System Settings;
    /// call [`super::settings::open`] for that.
    pub fn show(
        mtm: MainThreadMarker,
        spec: GuideSpec,
        events: impl GuideEvents + 'static,
    ) -> Self {
        let tray = spec
            .pane
            .accepts_drop()
            .then(TrayApp::current)
            .flatten()
            .map(|app| Tray::new(mtm, app));
        let inner = Rc::new(Inner {
            mtm,
            spec,
            events: Box::new(events),
            labels: labels::load(),
            card: RefCell::new(Card::new(mtm)),
            tray: RefCell::new(tray),
            pointer: RefCell::new(Pointer::new(mtm)),
            fresh_arrow: Cell::new(false),
            state: RefCell::new(TickState {
                windows: SettingsWindows::new(),
                clicks: windows::Clicks::new(),
                progress: Progress::new(),
                grant: None,
                rendered: None,
                ticks: 0,
                saw_settings: false,
                idle: 0,
            }),
            timer: RefCell::new(None),
            closed: Cell::new(false),
        });

        let weak: Weak<Inner> = Rc::downgrade(&inner);
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if let Some(inner) = weak.upgrade() {
                inner.tick();
            }
        });
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(TICK_SECONDS, true, &block)
        };
        *inner.timer.borrow_mut() = Some(timer);
        inner.tick();

        Self { inner }
    }

    pub fn close(&self) {
        self.inner.close();
    }

    pub fn is_closed(&self) -> bool {
        self.inner.closed.get()
    }
}

impl Drop for PermissionGuide {
    fn drop(&mut self) {
        self.inner.close();
    }
}

impl Inner {
    fn tick(&self) {
        if self.closed.get() {
            return;
        }
        let mut events = Vec::new();
        self.update(&mut events);

        for event in events {
            match event {
                Event::Grant(grant) => {
                    if grant.is_done() {
                        self.close();
                    }
                    self.events.on_grant(grant);
                }
                Event::SettingsClosed => {
                    self.close();
                    self.events.on_settings_closed();
                }
                Event::Dismissed => {
                    self.close();
                    self.events.on_dismissed();
                }
                Event::Step(step) => self.events.on_step(step),
            }
        }
    }

    /// Updates the card and collects events, which fire once nothing is
    /// borrowed.
    fn update(&self, events: &mut Vec<Event>) {
        let (dropped, dismissed) = self.tray.borrow().as_ref().map_or((false, false), |tray| {
            (tray.take_dropped(), tray.take_dismissed())
        });
        if dismissed {
            events.push(Event::Dismissed);
            return;
        }
        let mut state = self.state.borrow_mut();
        state.ticks = state.ticks.wrapping_add(1);

        // While the user authenticates, the grant can land at any moment:
        // look every tick so the card goes away with the dialogs.
        let authenticating = state
            .rendered
            .is_some_and(|rendered| rendered.step == Some(Step::Authenticate));
        if state.grant.is_none() || authenticating || state.ticks.is_multiple_of(GRANT_EVERY_TICKS)
        {
            let grant = (self.spec.is_granted)();
            if state.grant != Some(grant) {
                let first = state.grant.is_none();
                state.grant = Some(grant);
                if grant.is_done() || !first {
                    events.push(Event::Grant(grant));
                }
                if grant.is_done() {
                    return;
                }
            }
        }

        let Some(grant) = state.grant else {
            return;
        };

        let pid = settings::pid();
        let on_screen = windows::on_screen();
        let own = pid.map(|pid| windows::of_process(&on_screen, pid));
        let settings_state = state.windows.classify(own.as_deref());
        match settings_state {
            SettingsState::NotRunning if state.saw_settings => {
                events.push(Event::SettingsClosed);
                return;
            }
            SettingsState::Main { .. } | SettingsState::Busy { .. } => state.saw_settings = true,
            SettingsState::NotRunning | SettingsState::Offscreen => {}
        }
        if settings_state.window().is_some() {
            state.idle = 0;
        } else if !state.saw_settings {
            state.idle += 1;
            if state.idle >= IDLE_TICKS {
                events.push(Event::SettingsClosed);
                return;
            }
        }
        let scene = Scene {
            menu: open_menu(&on_screen, pid),
            dialogs: own
                .as_deref()
                .map(|own| state.windows.dialogs(own))
                .unwrap_or_default(),
            prompt: settings::auth_prompt_among(&on_screen),
            dropped,
            click: state.clicks.take(),
        };
        let step = state.progress.current(self.spec.pane, grant, &scene);
        let anchored = step.and_then(|step| anchor(step, &scene, settings_state.window()));
        let bar_width = anchored.filter(|anchor| anchor.bar).map(|anchor| {
            anchor
                .target
                .width
                .clamp(BAR_MIN_WIDTH, BAR_MAX_WIDTH)
                .round() as i64
        });
        let rendered = Rendered {
            grant,
            step,
            bar_width,
        };
        let changed = state.rendered != Some(rendered);
        if changed {
            if let Some(step) =
                step.filter(|step| state.rendered.and_then(|r| r.step) != Some(*step))
            {
                events.push(Event::Step(step));
            }
            state.rendered = Some(rendered);
        }
        drop(state);

        if changed {
            self.render(rendered);
        }

        if let Some(tray) = self.tray.borrow().as_ref() {
            // Over another app the tray would only be in the way.
            let shown = pid.is_some_and(settings::is_frontmost);
            match anchored.filter(|_| shown) {
                Some(anchor) => self.place_tray(tray, anchor),
                None => tray.hide(),
            }
            return;
        }

        let card = self.card.borrow();
        let mut pointer = self.pointer.borrow_mut();
        let (Some(extent), Some(pid)) = (settings_state.extent(), pid) else {
            card.hide();
            pointer.hide();
            return;
        };
        // Over another app the card would only be in the way.
        if !settings::is_frontmost(pid) {
            card.hide();
            pointer.hide();
            return;
        }
        match (step, anchored) {
            (Some(_), Some(anchor)) => self.place_against(&card, &mut pointer, anchor),
            // macOS's own prompt is up: the card would only cover it.
            (Some(_), None) => {
                card.hide();
                pointer.hide();
            }
            (None, _) => {
                pointer.hide();
                self.place_beside(&card, extent);
            }
        }
    }

    /// Places the card against the window the current step is about, with
    /// an arrow from the card to the control to click.
    fn place_against(&self, card: &Card, pointer: &mut Pointer, anchor: Anchor) {
        let placed = windows::Flip::current(self.mtm).and_then(|flip| {
            let screens = windows::visible_frames(self.mtm, flip);
            let size = card.size();
            let (origin, _) =
                layout::against(anchor.target, anchor.edges, anchor.align, &screens, size)?;
            Some((flip, origin, size))
        });
        let Some((flip, origin, size)) = placed else {
            card.hide();
            pointer.hide();
            return;
        };
        card.show(flip.to_appkit(Rect::from_origin_size(origin, size)));
        match card.arrow_tail().zip(anchor.aim) {
            Some((tail, aim)) => {
                let tail = Point {
                    x: origin.x + tail.x,
                    y: origin.y + tail.y,
                };
                pointer.show(flip, tail, aim, self.fresh_arrow.replace(false));
            }
            None => pointer.hide(),
        }
    }

    /// Places the tray along the list, under System Settings' window.
    fn place_tray(&self, tray: &Tray, anchor: Anchor) {
        let placed = windows::Flip::current(self.mtm).and_then(|flip| {
            let screens = windows::visible_frames(self.mtm, flip);
            let size = tray.size();
            let (origin, _) =
                layout::against(anchor.target, anchor.edges, anchor.align, &screens, size)?;
            Some(flip.to_appkit(Rect::from_origin_size(origin, size)))
        });
        match placed {
            Some(frame) => tray.show(frame),
            None => tray.hide(),
        }
    }

    /// Places the list of steps clear of all System Settings' windows.
    fn place_beside(&self, card: &Card, extent: Rect) {
        let Some(flip) = windows::Flip::current(self.mtm) else {
            card.hide();
            return;
        };
        let screens = windows::visible_frames(self.mtm, flip);
        let size = card.size();
        match layout::place(extent, &screens, size) {
            Some((origin, _)) => card.show(flip.to_appkit(Rect::from_origin_size(origin, size))),
            None => card.hide(),
        }
    }

    fn render(&self, rendered: Rendered) {
        let Rendered {
            grant,
            step: current,
            bar_width,
        } = rendered;
        let strings = &self.spec.strings;
        if let Some(tray) = self.tray.borrow_mut().as_mut() {
            // The tray shows only during its steps; the prompt hides it.
            if let (Some(step), Some(width)) = (current, bar_width) {
                tray.set_content(&TrayContent {
                    warning: step == Step::ReplaceApp,
                    instruction: unquote(self.labels.spans(&(strings.step)(step))),
                    reason: (strings.reason)(step).map(|reason| self.labels.fill(&reason)),
                    close: strings.close.clone(),
                    width: width as f64,
                });
            }
            return;
        }
        let list = steps(self.spec.pane, grant);
        let notice = (grant == Grant::Partial).then(|| self.labels.fill(&strings.partial));
        let content = match current.and_then(|current| {
            let index = list.iter().position(|step| *step == current.listed_as())?;
            Some((current, index))
        }) {
            Some((step, index)) => CardContent::Step(StepContent {
                cue: cue(step),
                instruction: unquote(self.labels.spans(&(strings.step)(step))),
                reason: (strings.reason)(step).map(|reason| self.labels.fill(&reason)),
                notice,
                index,
                count: list.len(),
                bar_width: bar_width.map(|width| width as f64),
            }),
            None => CardContent::List(ListContent {
                title: self.labels.fill(&strings.title),
                notice,
                steps: list
                    .iter()
                    .map(|step| self.labels.fill(&(strings.step)(*step)))
                    .collect(),
            }),
        };
        self.card.borrow_mut().set_content(&content);
        self.fresh_arrow.set(true);
    }

    fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.invalidate();
        }
        let card = self.card.borrow();
        card.hide();
        card.close();
        if let Some(tray) = self.tray.borrow().as_ref() {
            tray.hide();
            tray.close();
        }
        self.pointer.borrow_mut().close();
    }
}

/// What leads the eye during `step`. The card sits right next to the
/// control of each step it shows for, and points at it.
fn cue(step: Step) -> Option<Cue> {
    match step {
        // No one control to point at: the review has several OKs, the app
        // can sit anywhere in the picker, and the prompt explains itself.
        // The button under the review's OKs has not been measured. The
        // tray's steps never show on the card.
        Step::DragApp
        | Step::ReplaceApp
        | Step::ConfirmReview
        | Step::AllowOverride
        | Step::LocateApp
        | Step::Authenticate => None,
        Step::AddApp | Step::RemoveApp | Step::PickApp | Step::ChooseScope => Some(Cue::Arrow),
    }
}

/// The pop-up menu that System Settings, or the Privacy & Security extension
/// that draws its + menus, shows.
fn open_menu(on_screen: &[windows::OwnedWindow], settings_pid: Option<i32>) -> Option<Rect> {
    let menus: Vec<&windows::OwnedWindow> = on_screen
        .iter()
        .filter(|w| w.info.layer == windows::POPUP_MENU_LAYER)
        .collect();
    if menus.is_empty() {
        return None;
    }
    if let Some(menu) = menus.iter().find(|w| Some(w.pid) == settings_pid) {
        return Some(menu.info.bounds);
    }
    let pane = settings::pane_pids();
    menus
        .iter()
        .find(|w| pane.contains(&w.pid))
        .map(|w| w.info.bounds)
}
