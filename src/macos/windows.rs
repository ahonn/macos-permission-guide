//! Reads on-screen windows and screen frames, in Quartz coordinates.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowName, kCGWindowNumber,
    kCGWindowOwnerPID, CGEvent, CGEventSource, CGEventSourceStateID, CGEventType,
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
};

use crate::{
    geometry::{Point, Rect},
    progress::Click,
    snapshot::WindowInfo,
};

/// Notices left clicks anywhere, from the system's count of them. Reading
/// the count and the pointer's location needs no permission; seeing the
/// clicks themselves would.
pub struct Clicks {
    seen: u32,
}

impl Clicks {
    pub fn new() -> Self {
        Self { seen: count() }
    }

    /// The clicks since the last call, with where the pointer is now.
    pub fn take(&mut self) -> Option<Click> {
        let now = count();
        let new = now.wrapping_sub(self.seen);
        self.seen = now;
        (new > 0).then(|| {
            let at = CGEvent::location(CGEvent::new(None).as_deref());
            Click {
                count: new,
                at: Point { x: at.x, y: at.y },
            }
        })
    }
}

fn count() -> u32 {
    CGEventSource::counter_for_event_type(
        CGEventSourceStateID::CombinedSessionState,
        CGEventType::LeftMouseDown,
    )
}

/// The pop-up menu window level, `kCGPopUpMenuWindowLevel`.
pub const POPUP_MENU_LAYER: i32 = 101;

/// An on-screen window and the process that owns it.
#[derive(Debug, Clone, Copy)]
pub struct OwnedWindow {
    pub pid: i32,
    pub info: WindowInfo,
}

/// All on-screen windows, front to back.
///
/// Window numbers, layers, bounds and owners need no permission. Window names
/// would need Screen Recording, so they are not read.
pub fn on_screen() -> Vec<OwnedWindow> {
    entries().iter().filter_map(|entry| owned(entry)).collect()
}

/// Whether macOS gives this process the title of another process's normal
/// window, which takes Screen Recording.
pub fn sees_other_titles() -> bool {
    let own = std::process::id() as i32;
    // SAFETY: a constant string of Core Graphics.
    let title = unsafe { kCGWindowName };
    entries().iter().any(|entry| {
        owned(entry).is_some_and(|w| w.pid != own && w.info.layer == 0)
            && entry.get(title).is_some_and(|name| {
                name.downcast_ref::<CFString>()
                    .is_some_and(|name| !name.to_string().is_empty())
            })
    })
}

fn owned(entry: &CFDictionary<CFString, CFType>) -> Option<OwnedWindow> {
    // SAFETY: constant strings of Core Graphics.
    let (pid, id, layer) = unsafe { (kCGWindowOwnerPID, kCGWindowNumber, kCGWindowLayer) };
    Some(OwnedWindow {
        pid: number(entry, pid)? as i32,
        info: WindowInfo {
            id: number(entry, id)? as u32,
            layer: number(entry, layer)? as i32,
            bounds: bounds(entry)?,
        },
    })
}

fn entries() -> Vec<CFRetained<CFDictionary<CFString, CFType>>> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
        return Vec::new();
    };
    // SAFETY: CGWindowListCopyWindowInfo returns an array of dictionaries
    // keyed by strings.
    let list = unsafe {
        CFRetained::cast_unchecked::<objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>>(
            list,
        )
    };
    list.iter().collect()
}

/// The windows in `windows` that process `pid` owns.
pub fn of_process(windows: &[OwnedWindow], pid: i32) -> Vec<WindowInfo> {
    windows
        .iter()
        .filter(|w| w.pid == pid)
        .map(|w| w.info)
        .collect()
}

fn number(entry: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<i64> {
    entry.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
}

fn bounds(entry: &CFDictionary<CFString, CFType>) -> Option<Rect> {
    // SAFETY: a constant string of Core Graphics.
    let value = entry.get(unsafe { kCGWindowBounds })?;
    let dictionary = value.downcast_ref::<CFDictionary>()?;
    let mut rect = CGRect::default();
    // SAFETY: the dictionary is the one Core Graphics made for a rectangle,
    // and `rect` outlives the call.
    unsafe { CGRectMakeWithDictionaryRepresentation(Some(dictionary), &mut rect) }.then(|| {
        Rect::new(
            rect.origin.x,
            rect.origin.y,
            rect.size.width,
            rect.size.height,
        )
    })
}

/// Converts between AppKit's coordinates, with the origin at the bottom-left
/// of the primary display and y growing upward, and Quartz's, with the origin
/// at its top-left and y growing downward.
#[derive(Debug, Clone, Copy)]
pub struct Flip {
    primary_height: f64,
}

impl Flip {
    /// The primary display is the first screen, which holds the menu bar at
    /// login. `NSScreen::mainScreen` is the one with the key window instead.
    pub fn current(mtm: MainThreadMarker) -> Option<Self> {
        let screens = NSScreen::screens(mtm);
        let primary = screens.iter().next()?;
        Some(Self {
            primary_height: primary.frame().size.height,
        })
    }

    pub fn point_to_quartz(self, point: CGPoint) -> Point {
        Point {
            x: point.x,
            y: self.primary_height - point.y,
        }
    }

    pub fn to_quartz(self, frame: CGRect) -> Rect {
        Rect::new(
            frame.origin.x,
            self.primary_height - frame.origin.y - frame.size.height,
            frame.size.width,
            frame.size.height,
        )
    }

    pub fn to_appkit(self, rect: Rect) -> CGRect {
        CGRect::new(
            CGPoint::new(rect.x, self.primary_height - rect.y - rect.height),
            CGSize::new(rect.width, rect.height),
        )
    }
}

/// The visible frames of all displays, without the menu bar and the Dock.
pub fn visible_frames(mtm: MainThreadMarker, flip: Flip) -> Vec<Rect> {
    NSScreen::screens(mtm)
        .iter()
        .map(|screen| flip.to_quartz(screen.visibleFrame()))
        .collect()
}
