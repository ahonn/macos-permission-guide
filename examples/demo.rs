//! Opens System & App Protection Override and shows the card beside it.
//!
//! Run with `cargo run -p macos-permission-guide --example demo`. The card
//! only shows while System Settings is the frontmost app. The demo reports
//! the grant as missing, so the card stays until the demo quits after
//! `GUIDE_DEMO_SECONDS` (30 by default).

#[cfg(target_os = "macos")]
fn main() {
    use macos_permission_guide::{
        macos::settings, Grant, GuideEvents, GuideSpec, GuideStrings, Pane, PermissionGuide, Step,
    };
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

    struct Events;
    impl GuideEvents for Events {
        fn on_grant(&self, grant: Grant) {
            println!("grant: {grant:?}");
        }
        fn on_settings_closed(&self) {
            println!("System Settings closed");
            std::process::exit(0);
        }
    }

    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let pane = Pane::ProtectionOverride;
    if !settings::open(pane) {
        eprintln!("macOS refused {}", pane.deeplink().url());
    }

    let spec = GuideSpec {
        pane,
        is_granted: Box::new(|| Grant::Missing),
        strings: GuideStrings {
            title: "Allow Demo in {ACCESSIBILITY}".into(),
            reason: Box::new(|step| match step {
                Step::ChooseScope => Some("Demo reads the badges in the Dock.".into()),
                Step::ConfirmReview => Some("Demo uses this only to read the Dock.".into()),
                _ => None,
            }),
            partial: "Demo is in the list, but it cannot read the Dock yet.".into(),
            close: "Close".into(),
            step: Box::new(|step| {
                match step {
                    Step::DragApp => "Drag Demo into the list above.",
                    Step::ReplaceApp => {
                        "Still not allowed? Select Demo in the list, click −, then drag it in again."
                    }
                    Step::RemoveApp => "Select Demo and click −.",
                    Step::AddApp => "Click + below the list.",
                    Step::PickApp => {
                        "Choose Demo under “{ACCESSIBILITY_ADD_MENU_RECENTLY_REQUESTED}”."
                    }
                    Step::ChooseScope => "Click “{ACCESSIBILITY_ADD_BYPASS}”.",
                    Step::LocateApp => "Select Demo in Applications.",
                    Step::ConfirmReview => "Click “{BYPASS_APPROVAL_OK}” on each item.",
                    Step::AllowOverride => "Click “{ACCESSIBILITY_BYPASS_ALLOW}”.",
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
