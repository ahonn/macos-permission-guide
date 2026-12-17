//! Opens a Privacy & Security list on the running macOS, and shows the guide
//! beside it.
//!
//! Run with `cargo run --example demo`. The list is the one that lets an app
//! control other apps; add `-- full-disk-access` or `-- screen-recording` for
//! the others. The guide only shows while System
//! Settings is the frontmost app. The demo quits when the user closes the
//! guide, or after `GUIDE_DEMO_SECONDS` (30 by default).
//!
//! Started from a terminal, the demo cannot see its own grant, because macOS
//! checks the terminal instead. `scripts/demo-app.sh` builds it as Demo.app
//! and opens it: then the demo also quits when the user allows it. Allowing
//! it gives it real access. Remove the access afterwards with
//! `tccutil reset All dev.ahonn.macos-permission-guide.demo`.
//!
//! Set `GUIDE_DEMO_NO_CHECK` to walk through the steps without the check, for
//! example where System Integrity Protection is off: every app has Full Disk
//! Access there.

#[cfg(target_os = "macos")]
fn main() {
    use macos_permission_guide::{
        macos::{os_version, probe, settings, trust},
        Grant, GuideEvents, GuideSpec, GuideStrings, Pane, PermissionGuide, Step,
    };
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_core_graphics::CGRequestScreenCaptureAccess;
    use objc2_foundation::NSBundle;

    struct Events;
    impl GuideEvents for Events {
        fn on_grant(&self, grant: Grant) {
            println!("grant: {grant:?}");
            if grant.is_done() {
                std::process::exit(0);
            }
        }
        fn on_settings_closed(&self) {
            println!("System Settings closed");
            std::process::exit(0);
        }
        fn on_dismissed(&self) {
            println!("guide closed");
            std::process::exit(0);
        }
        fn on_step(&self, step: Step) {
            println!("step: {}", step.name());
        }
    }

    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let list = std::env::args().nth(1).unwrap_or_default();
    let (pane, name, allow, confirm): (_, _, _, fn() -> Grant) = match list.as_str() {
        "full-disk-access" => (
            Pane::full_disk_access(os_version()),
            "{ALL_FILES}",
            ("{FDA_ASK_BYPASS}", "{FDA_REVIEW_ALLOW}"),
            || match probe::full_disk_access() {
                Some(true) => Grant::Granted,
                _ => Grant::Missing,
            },
        ),
        "screen-recording" => (
            Pane::screen_recording(os_version()),
            "{SCREENANDAUDIOCAPTURE}",
            ("", ""),
            probe::screen_recording,
        ),
        _ => (
            Pane::control_apps(os_version()),
            "{ACCESSIBILITY}",
            ("{ACCESSIBILITY_ADD_BYPASS}", "{ACCESSIBILITY_BYPASS_ALLOW}"),
            || match trust::is_trusted(false, Some(trust::ALL_APPLICATIONS)) {
                true => Grant::Granted,
                false => Grant::Missing,
            },
        ),
    };
    let bundled = NSBundle::mainBundle()
        .bundlePath()
        .to_string()
        .ends_with(".app");
    let checked = bundled && std::env::var_os("GUIDE_DEMO_NO_CHECK").is_none();
    // From macOS 27.3 the request shows no dialog. It lists the app under
    // "Recently Requested" in the + menu, where the guide points.
    if bundled && pane == Pane::ProtectionOverride {
        trust::is_trusted(true, Some(trust::ALL_APPLICATIONS));
    }
    // It also lists the app under Screen & System Audio Recording.
    if bundled && pane == Pane::RequestedScreenRecording {
        CGRequestScreenCaptureAccess();
    }
    if !settings::open(pane) {
        eprintln!("macOS refused {}", pane.deeplink().url());
    }

    let spec = GuideSpec {
        pane,
        is_granted: Box::new(move || if checked { confirm() } else { Grant::Missing }),
        strings: GuideStrings {
            title: format!("Allow Demo in {name}"),
            reason: Box::new(move |step| match (pane, step) {
                (Pane::ProtectionOverride, Step::ChooseScope) => {
                    Some("Demo reads the badges in the Dock.".into())
                }
                (Pane::ProtectionOverride, Step::ConfirmReview) => {
                    Some("Demo uses this only to read the Dock.".into())
                }
                (_, Step::TurnOnApp) => Some("Not in the list? Click + and add it.".into()),
                (_, Step::AddApp) if pane != Pane::ProtectionOverride => {
                    Some("Already in the list? Turn on its switch.".into())
                }
                _ => None,
            }),
            partial: "Demo is in the list, but it cannot read the Dock yet.".into(),
            close: "Close".into(),
            step: Box::new(move |step| {
                match step {
                    Step::DragApp => "Drag Demo into the list above.",
                    Step::ReplaceApp => {
                        "Still not allowed? Select Demo in the list, click −, then drag it in again."
                    }
                    Step::RemoveApp => "Select Demo and click −.",
                    Step::OpenList => return format!("Click “{name}”."),
                    Step::TurnOnApp => "Turn on Demo’s switch.",
                    Step::AddApp => "Click + below the list.",
                    Step::PickApp => {
                        "Choose Demo under “{ACCESSIBILITY_ADD_MENU_RECENTLY_REQUESTED}”."
                    }
                    Step::ChooseScope => return format!("Click “{}”.", allow.0),
                    Step::LocateApp => "Select Demo in Applications.",
                    Step::ConfirmReview => "Click “{BYPASS_APPROVAL_OK}” on each item.",
                    Step::AllowOverride => return format!("Click “{}”.", allow.1),
                    Step::Authenticate => "Enter your password or use Touch ID.",
                }
                .into()
            }),
        },
    };
    let _guide = PermissionGuide::show(mtm, spec, Events);

    let seconds: u64 = std::env::var("GUIDE_DEMO_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        std::process::exit(0);
    });

    app.run();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
