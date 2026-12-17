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
    labels, settings,
    tray::{self, Tile, Tray, TrayApp, TrayContent},
    windows,
};
use crate::{
    geometry::Rect,
    grant::Grant,
    layout,
    pane::Pane,
    progress::{anchor, Anchor, Progress, Scene, BAR_MAX_WIDTH, BAR_MIN_WIDTH},
    snapshot::{SettingsState, SettingsWindows},
    steps::{steps, Step},
    text::{unquote, Labels},
};

/// How often the tray follows System Settings' windows.
const TICK_SECONDS: f64 = 0.12;
/// The grant check talks to the TCC daemon, so it runs every few ticks.
const GRANT_EVERY_TICKS: u32 = 4;
/// The guide closes when System Settings has not shown for this many ticks,
/// about 10 seconds: it never opened.
const IDLE_TICKS: u32 = 84;

/// The host's text. `{KEY}` in any of it becomes System Settings' label for
/// that key; see [`crate::text`].
pub struct GuideStrings {
    /// Names the tray for VoiceOver, such as "Allow MyApp in
    /// {ACCESSIBILITY}".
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

/// What the guide tells its host. All are called on the main thread, after
/// [`PermissionGuide::show`] has returned and the guide has updated itself, so
/// the host may close or drop the guide from them. A closed guide calls
/// nothing more.
pub trait GuideEvents {
    /// The grant changed. The guide has closed itself when
    /// [`Grant::is_done`] is true.
    fn on_grant(&self, _grant: Grant) {}
    /// System Settings quit after showing a window, or it did not show for
    /// a while. The guide has closed itself.
    fn on_settings_closed(&self) {}
    /// The user closed the tray. The guide has closed itself.
    fn on_dismissed(&self) {}
    /// The tray moved on to `step`.
    fn on_step(&self, _step: Step) {}
}

/// A running guide. Dropping it closes the tray.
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
    /// `None` when the app's bundle or executable cannot be found.
    tray: RefCell<Option<Tray>>,
    state: RefCell<TickState>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    closed: Cell<bool>,
}

struct TickState {
    windows: SettingsWindows,
    clicks: windows::Clicks,
    progress: Progress,
    grant: Option<Grant>,
    /// What the tray shows: the grant and the step it marks.
    rendered: Option<Rendered>,
    ticks: u32,
    saw_settings: bool,
    /// Ticks in a row without System Settings on screen.
    idle: u32,
}

/// What the tray shows: the grant, the step it is on, its width in whole
/// points, and whether it has room for the app's tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rendered {
    grant: Grant,
    step: Option<Step>,
    width: Option<i64>,
    tile: bool,
}

enum Event {
    Grant(Grant),
    SettingsClosed,
    Dismissed,
    Step(Step),
}

/// Tells `host` about `events` in order. `close` closes the guide, which sets
/// `closed`; so can the host, and then the rest of the events are dropped.
fn deliver(events: Vec<Event>, closed: &Cell<bool>, close: impl Fn(), host: &dyn GuideEvents) {
    for event in events {
        if closed.get() {
            return;
        }
        match event {
            Event::Grant(grant) => {
                if grant.is_done() {
                    close();
                }
                host.on_grant(grant);
            }
            Event::SettingsClosed => {
                close();
                host.on_settings_closed();
            }
            Event::Dismissed => {
                close();
                host.on_dismissed();
            }
            Event::Step(step) => host.on_step(step),
        }
    }
}

impl PermissionGuide {
    /// Starts following System Settings, from the main run loop's next turns.
    /// It does not open System Settings; call [`super::settings::open`] for
    /// that.
    pub fn show(
        mtm: MainThreadMarker,
        spec: GuideSpec,
        events: impl GuideEvents + 'static,
    ) -> Self {
        let labels = labels::load();
        let tray = TrayApp::current().map(|app| {
            let tray = Tray::new(mtm, app);
            tray.set_title(&labels.fill(&spec.strings.title));
            tray
        });
        let inner = Rc::new(Inner {
            mtm,
            spec,
            events: Box::new(events),
            labels,
            tray: RefCell::new(tray),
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
        // SAFETY: the timer fires on this thread, the main one, where the
        // block's contents live.
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(TICK_SECONDS, true, &block)
        };
        *inner.timer.borrow_mut() = Some(timer);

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
        deliver(events, &self.closed, || self.close(), &*self.events);
    }

    /// Updates the tray and collects events, which fire once nothing is
    /// borrowed.
    fn update(&self, events: &mut Vec<Event>) {
        let (dropped, dismissed) = self.tray.borrow().as_ref().map_or((None, false), |tray| {
            (tray.take_dropped(), tray.take_dismissed())
        });
        if dismissed {
            events.push(Event::Dismissed);
            return;
        }
        let mut state = self.state.borrow_mut();
        state.ticks = state.ticks.wrapping_add(1);

        // While the user authenticates, the grant can land at any moment:
        // look every tick so the tray goes away with the dialogs.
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
            SettingsState::Shown(_) => state.saw_settings = true,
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
        let mut scene = Scene {
            window: settings_state.window(),
            menu: open_menu(&on_screen, pid),
            dialogs: own
                .as_deref()
                .map(|own| state.windows.dialogs(own))
                .unwrap_or_default(),
            prompt: settings::auth_prompt_among(&on_screen),
            dropped: dropped.and_then(|at| {
                windows::Flip::current(self.mtm).map(|flip| flip.point_to_quartz(at))
            }),
            click: state.clicks.take(),
        };
        let step = state.progress.current(self.spec.pane, grant, &scene);
        state.progress.hold(&mut scene);
        let anchored = step.and_then(|step| anchor(step, &scene));
        let width = anchored.map(|anchor| {
            let width = if anchor.bar {
                anchor.target.width.clamp(BAR_MIN_WIDTH, BAR_MAX_WIDTH)
            } else {
                tray::WIDTH
            };
            width.round() as i64
        });
        let tile = anchored.is_some_and(|anchor| anchor.tile);
        let rendered = Rendered {
            grant,
            step,
            width,
            tile,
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
            // Over another app the tray would only be in the way. Without an
            // anchor, macOS's own prompt is up, and the tray would cover it.
            let shown = pid.is_some_and(settings::is_frontmost);
            match anchored.filter(|_| shown) {
                Some(anchor) => self.place_tray(tray, anchor),
                None => tray.hide(),
            }
        }
    }

    /// Places the tray against the window the current step is about, with
    /// its cue toward that window.
    fn place_tray(&self, tray: &Tray, anchor: Anchor) {
        let placed = windows::Flip::current(self.mtm).and_then(|flip| {
            let screens = windows::visible_frames(self.mtm, flip);
            let size = tray.size();
            let (origin, edge) =
                layout::against(anchor.target, anchor.edges, anchor.align, &screens, size)?;
            Some((flip.to_appkit(Rect::from_origin_size(origin, size)), edge))
        });
        match placed {
            Some((frame, edge)) => {
                tray.point(anchor.beside.unwrap_or(edge));
                tray.show(frame);
            }
            None => tray.hide(),
        }
    }

    fn render(&self, rendered: Rendered) {
        let Rendered {
            grant,
            step: current,
            width,
            tile: has_tile,
        } = rendered;
        // The tray shows only during a step; the prompt hides it.
        let (Some(step), Some(width)) = (current, width) else {
            return;
        };
        let strings = &self.spec.strings;
        let pane = self.spec.pane;
        let tile = if pane.accepts_drop() {
            Tile::Drag
        } else {
            let list = steps(pane, grant);
            Tile::Progress {
                index: step.position_in(list).unwrap_or(0),
                count: list.len(),
            }
        };
        if let Some(tray) = self.tray.borrow_mut().as_mut() {
            tray.set_content(&TrayContent {
                warning: step == Step::ReplaceApp,
                notice: (grant == Grant::Partial).then(|| self.labels.fill(&strings.partial)),
                instruction: unquote(self.labels.spans(&(strings.step)(step))),
                reason: (strings.reason)(step).map(|reason| self.labels.fill(&reason)),
                tile: has_tile.then_some(tile),
                close: strings.close.clone(),
                width: width as f64,
            });
        }
    }

    fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.invalidate();
        }
        if let Some(tray) = self.tray.borrow().as_ref() {
            tray.hide();
            tray.close();
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes down what it hears, and closes the guide when the grant changes.
    struct Host {
        closed: Rc<Cell<bool>>,
        heard: RefCell<Vec<&'static str>>,
    }

    impl GuideEvents for Host {
        fn on_grant(&self, _grant: Grant) {
            self.heard.borrow_mut().push("grant");
            self.closed.set(true);
        }
        fn on_step(&self, _step: Step) {
            self.heard.borrow_mut().push("step");
        }
    }

    #[test]
    fn a_host_that_closes_the_guide_hears_nothing_more() {
        let closed = Rc::new(Cell::new(false));
        let host = Host {
            closed: closed.clone(),
            heard: RefCell::default(),
        };
        let events = vec![
            Event::Step(Step::RemoveApp),
            Event::Grant(Grant::Partial),
            Event::Step(Step::AddApp),
        ];
        deliver(events, &closed, || closed.set(true), &host);
        assert_eq!(*host.heard.borrow(), ["step", "grant"]);
    }
}
