//! Works out what System Settings is showing from its on-screen windows.
//!
//! Window frames, layers and owners can be read without any permission,
//! unlike window titles, so the guide can run before the app has access. The
//! caller lists the windows that belong to System Settings' process, matched
//! by process identifier: the owner name can be missing or localized.

use crate::geometry::Rect;

/// One on-screen window, as `CGWindowListCopyWindowInfo` reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub layer: i32,
    pub bounds: Rect,
}

/// What System Settings is showing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingsState {
    NotRunning,
    /// Running without a window on screen: closed, minimized, hidden, or on
    /// another Space.
    Offscreen,
    /// Only the main window.
    Main {
        window: Rect,
    },
    /// The main window and at least one more, such as a sheet or the app
    /// picker. `extent` covers all of them, since a sheet can reach past the
    /// main window.
    Busy {
        window: Rect,
        extent: Rect,
    },
}

impl SettingsState {
    /// The area the card must stay clear of, if System Settings is on screen.
    pub fn extent(&self) -> Option<Rect> {
        match self {
            SettingsState::Main { window } => Some(*window),
            SettingsState::Busy { extent, .. } => Some(*extent),
            SettingsState::NotRunning | SettingsState::Offscreen => None,
        }
    }

    /// System Settings' main window, if it is on screen.
    pub fn window(&self) -> Option<Rect> {
        match self {
            SettingsState::Main { window } | SettingsState::Busy { window, .. } => Some(*window),
            SettingsState::NotRunning | SettingsState::Offscreen => None,
        }
    }
}

/// Layers that hold windows the user works in: normal windows (0), floating
/// windows (3) and modal panels (8). Menus, tooltips and the menu bar sit
/// higher and are ignored.
const CONTENT_LAYERS: std::ops::RangeInclusive<i32> = 0..=8;

/// Windows shorter than this, such as tooltips or a sliver left by an
/// animation, are ignored.
const MIN_HEIGHT: f64 = 60.0;

/// Classifies System Settings' windows from one snapshot to the next.
///
/// It remembers the main window, because a sheet can be larger than the
/// window it belongs to.
#[derive(Debug, Default)]
pub struct SettingsWindows {
    main_id: Option<u32>,
}

impl SettingsWindows {
    pub fn new() -> Self {
        Self::default()
    }

    /// `windows` is `None` when System Settings is not running, and otherwise
    /// lists its on-screen windows in any order.
    /// The content windows besides the main one, as of the last
    /// [`SettingsWindows::classify`]: dialogs, sheets and the password prompt.
    pub fn dialogs(&self, windows: &[WindowInfo]) -> Vec<WindowInfo> {
        windows
            .iter()
            .filter(|w| is_content(w) && Some(w.id) != self.main_id)
            .copied()
            .collect()
    }

    pub fn classify(&mut self, windows: Option<&[WindowInfo]>) -> SettingsState {
        let Some(windows) = windows else {
            self.main_id = None;
            return SettingsState::NotRunning;
        };

        let content: Vec<&WindowInfo> = windows.iter().filter(|w| is_content(w)).collect();

        let main = self
            .main_id
            .and_then(|id| content.iter().copied().find(|w| w.id == id))
            .or_else(|| {
                content
                    .iter()
                    .copied()
                    .max_by(|a, b| a.bounds.area().total_cmp(&b.bounds.area()))
            });
        let Some(main) = main else {
            return SettingsState::Offscreen;
        };
        self.main_id = Some(main.id);

        let extent = content
            .iter()
            .filter(|w| w.id != main.id)
            .fold(None, |extent: Option<Rect>, w| {
                Some(extent.map_or(w.bounds, |e| e.union(&w.bounds)))
            });

        match extent {
            None => SettingsState::Main {
                window: main.bounds,
            },
            Some(others) => SettingsState::Busy {
                window: main.bounds,
                extent: main.bounds.union(&others),
            },
        }
    }
}

fn is_content(window: &WindowInfo) -> bool {
    CONTENT_LAYERS.contains(&window.layer) && window.bounds.height >= MIN_HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u32, layer: i32, x: f64, y: f64, width: f64, height: f64) -> WindowInfo {
        WindowInfo {
            id,
            layer,
            bounds: Rect::new(x, y, width, height),
        }
    }

    const MAIN: Rect = Rect::new(100.0, 100.0, 700.0, 600.0);

    #[test]
    fn not_running_forgets_the_main_window() {
        let mut windows = SettingsWindows::new();
        windows.classify(Some(&[window(1, 0, 100.0, 100.0, 700.0, 600.0)]));
        assert_eq!(windows.classify(None), SettingsState::NotRunning);
        assert_eq!(windows.main_id, None);
    }

    #[test]
    fn no_content_window_is_offscreen() {
        let mut windows = SettingsWindows::new();
        assert_eq!(windows.classify(Some(&[])), SettingsState::Offscreen);
        // A menu and a tooltip do not count.
        let state = windows.classify(Some(&[
            window(2, 101, 100.0, 100.0, 200.0, 300.0),
            window(3, 0, 100.0, 100.0, 120.0, 20.0),
        ]));
        assert_eq!(state, SettingsState::Offscreen);
    }

    #[test]
    fn a_single_window_is_the_main_window() {
        let mut windows = SettingsWindows::new();
        let state = windows.classify(Some(&[window(1, 0, 100.0, 100.0, 700.0, 600.0)]));
        assert_eq!(state, SettingsState::Main { window: MAIN });
    }

    #[test]
    fn a_sheet_makes_it_busy_and_widens_the_extent() {
        let mut windows = SettingsWindows::new();
        windows.classify(Some(&[window(1, 0, 100.0, 100.0, 700.0, 600.0)]));
        // A sheet taller than the main window keeps the main window known.
        let state = windows.classify(Some(&[
            window(1, 0, 100.0, 100.0, 700.0, 600.0),
            window(9, 0, 150.0, 128.0, 600.0, 800.0),
        ]));
        assert_eq!(
            state,
            SettingsState::Busy {
                window: MAIN,
                extent: Rect::new(100.0, 100.0, 700.0, 828.0),
            }
        );
    }

    #[test]
    fn a_new_main_window_is_picked_when_the_old_one_closes() {
        let mut windows = SettingsWindows::new();
        windows.classify(Some(&[window(1, 0, 100.0, 100.0, 700.0, 600.0)]));
        let state = windows.classify(Some(&[window(5, 0, 0.0, 0.0, 700.0, 600.0)]));
        assert_eq!(
            state,
            SettingsState::Main {
                window: Rect::new(0.0, 0.0, 700.0, 600.0)
            }
        );
        assert_eq!(windows.main_id, Some(5));
    }

    #[test]
    fn extent_is_none_off_screen() {
        assert_eq!(SettingsState::Offscreen.extent(), None);
        assert_eq!(SettingsState::Main { window: MAIN }.extent(), Some(MAIN));
    }
}
