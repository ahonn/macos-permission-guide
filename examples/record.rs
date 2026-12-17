//! Prints the on-screen windows of System Settings, the processes that show
//! its sheets and password prompt, and every menu or panel above the normal
//! window layer, each time they change.
//!
//! Run with `cargo run --example record`, then walk
//! through a grant. Each line is `elapsed_ms owner pid layer id x,y wxh`.
//! Window titles need Screen Recording, so they are not read: the lines show
//! only what the guide itself can see. With `RECORD_SHOTS` set to a folder,
//! it also saves a screenshot at each change, named by the elapsed time.
//! With `RECORD_IGNORE` set to the host app's name, the host's own windows,
//! such as the tray, are left out.

#[cfg(target_os = "macos")]
fn main() {
    use std::{
        thread::sleep,
        time::{Duration, Instant},
    };

    use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
    use objc2_core_graphics::{
        kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerName,
        kCGWindowOwnerPID, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo,
        CGWindowListOption,
    };

    /// Processes that draw parts of the grant flow.
    const OWNERS: [&str; 4] = [
        "System Settings",
        "SecurityAgent",
        "coreautha",
        "UserNotificationCenter",
    ];

    fn number(entry: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<i64> {
        entry.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
    }

    fn snapshot(ignore: Option<&str>) -> Vec<String> {
        let options =
            CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
        let Some(list) = CGWindowListCopyWindowInfo(options, kCGNullWindowID) else {
            return Vec::new();
        };
        // SAFETY: the list holds dictionaries keyed by strings.
        let list = unsafe {
            CFRetained::cast_unchecked::<
                objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>,
            >(list)
        };
        // SAFETY: constant strings of Core Graphics.
        let (owner_name, owner_pid, window_layer, window_number, window_bounds) = unsafe {
            (
                kCGWindowOwnerName,
                kCGWindowOwnerPID,
                kCGWindowLayer,
                kCGWindowNumber,
                kCGWindowBounds,
            )
        };
        let mut lines = Vec::new();
        for entry in list.iter() {
            let owner = entry
                .get(owner_name)
                .and_then(|v| v.downcast_ref::<CFString>().map(|s| s.to_string()))
                .unwrap_or_default();
            let layer = number(&entry, window_layer).unwrap_or(0);
            // Layer 25 holds the menu bar's status items, which change on
            // their own.
            let ignored = ignore.is_some_and(|name| owner.starts_with(name));
            let wanted =
                OWNERS.contains(&owner.as_str()) || (layer != 0 && layer != 25 && !ignored);
            if !wanted || owner == "Window Server" {
                continue;
            }
            let mut rect = CGRect::default();
            let has_bounds = entry.get(window_bounds).is_some_and(|value| {
                let bounds = value.downcast_ref::<CFDictionary>();
                // SAFETY: the dictionary is the one Core Graphics made
                // for a rectangle, and `rect` outlives the call.
                unsafe { CGRectMakeWithDictionaryRepresentation(bounds, &mut rect) }
            });
            if !has_bounds {
                continue;
            }
            lines.push(format!(
                "{owner} {} {} {} {},{} {}x{}",
                number(&entry, owner_pid).unwrap_or(-1),
                layer,
                number(&entry, window_number).unwrap_or(-1),
                rect.origin.x,
                rect.origin.y,
                rect.size.width,
                rect.size.height,
            ));
        }
        lines
    }

    let seconds: u64 = std::env::var("RECORD_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(300);
    let shots = std::env::var("RECORD_SHOTS").ok();
    let ignore = std::env::var("RECORD_IGNORE").ok();
    let start = Instant::now();
    let mut last = Vec::new();
    while start.elapsed() < Duration::from_secs(seconds) {
        let now = snapshot(ignore.as_deref());
        if now != last {
            let ms = start.elapsed().as_millis();
            println!("--- {ms}");
            for line in &now {
                println!("{ms} {line}");
            }
            if let Some(folder) = &shots {
                let _ = std::process::Command::new("screencapture")
                    .args(["-x", "-t", "jpg", &format!("{folder}/{ms:06}.jpg")])
                    .status();
            }
            last = now;
        }
        sleep(Duration::from_millis(150));
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
