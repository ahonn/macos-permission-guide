//! The host may drop the guide from a callback, as `GuideEvents` promises,
//! even when the app has its access from the start.
//!
//! The guide lives on the main thread, so this test brings its own `main`. It
//! does not open System Settings, and the tray never shows.

#[cfg(target_os = "macos")]
fn main() {
    use std::cell::{Cell, RefCell};

    use macos_permission_guide::{
        Grant, GuideEvents, GuideSpec, GuideStrings, Pane, PermissionGuide,
    };
    use objc2::MainThreadMarker;
    use objc2_foundation::{NSDate, NSRunLoop};

    thread_local! {
        static GUIDE: RefCell<Option<PermissionGuide>> = const { RefCell::new(None) };
        static CALLS: Cell<u32> = const { Cell::new(0) };
    }

    struct Events;
    impl GuideEvents for Events {
        fn on_grant(&self, grant: Grant) {
            assert_eq!(grant, Grant::Granted);
            CALLS.set(CALLS.get() + 1);
            let guide = GUIDE.take().expect("show has returned the guide");
            assert!(guide.is_closed());
        }
    }

    let mtm = MainThreadMarker::new().expect("main thread");
    GUIDE.with_borrow_mut(|guide| {
        let spec = GuideSpec {
            pane: Pane::FullDiskAccess,
            is_granted: Box::new(|| Grant::Granted),
            strings: GuideStrings {
                title: String::new(),
                step: Box::new(|_| String::new()),
                reason: Box::new(|_| None),
                partial: String::new(),
                close: String::new(),
            },
        };
        *guide = Some(PermissionGuide::show(mtm, spec, Events));
    });
    assert_eq!(CALLS.get(), 0, "no callback before show returns");

    let run_loop = NSRunLoop::currentRunLoop();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while CALLS.get() == 0 && std::time::Instant::now() < deadline {
        run_loop.runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.05));
    }
    run_loop.runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.5));
    assert_eq!(CALLS.get(), 1, "the grant is reported once");
    assert!(GUIDE.with_borrow(Option::is_none));
    println!("callbacks: ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
