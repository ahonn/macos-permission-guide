# macos-permission-guide

Guides the user through a macOS privacy grant. A card sits beside System Settings, follows its window, and shows the step the user is on.

The crate knows nothing about its host app. The host supplies the text, the check that says whether access is granted, and what to do when the grant changes.

## What it covers

The guide covers the Privacy & Security list that lets an app control other apps. macOS gives this list a different name and flow on each version:

| macOS | List | Flow |
|---|---|---|
| 13 to 26 | Accessibility | A tray under the list. The user drags the app into the list, then authenticates. |
| 27.0 to 27.2 | Device Control and Data Access | The same as above. |
| 27.3 and later | System & App Protection Override | The user clicks +, picks the app, chooses to override system protections, confirms the review, allows the override, and authenticates. |

Before macOS 13, there is no guide. Full Disk Access and Screen Recording are not covered yet.

The guide reads System Settings' window frames to know which step the user is on. Window frames need no permission. The guide never reads window titles or contents.

## Usage

The crate is not on crates.io yet. Add it through git:

```toml
[target.'cfg(target_os = "macos")'.dependencies]
macos-permission-guide = { git = "https://github.com/ahonn/macos-permission-guide" }
```

Open the list, then show the guide on the main thread:

```rust
use macos_permission_guide::{
    macos::settings, Grant, GuideEvents, GuideSpec, GuideStrings, OsVersion, Pane,
    PermissionGuide, Step,
};

struct Events;

impl GuideEvents for Events {
    fn on_grant(&self, grant: Grant) {
        // The guide closes itself when `grant.is_done()`.
    }
}

let pane = Pane::control_apps(OsVersion::new(27, 3, 0)); // The running macOS version.
settings::open(pane);

let spec = GuideSpec {
    pane,
    is_granted: Box::new(|| Grant::Missing), // Your own check, called on each tick.
    strings: GuideStrings {
        title: "Allow MyApp in {ACCESSIBILITY}".into(),
        partial: "MyApp is in the list, but it cannot control other apps yet.".into(),
        close: "Close".into(),
        reason: Box::new(|_step| None),
        step: Box::new(|step| match step {
            Step::AddApp => "Click + below the list.".into(),
            // One line for each step.
            _ => String::new(),
        }),
    },
};

let guide = PermissionGuide::show(mtm, spec, Events);
// Keep `guide` alive. Dropping it closes the card.
```

In the text, `{KEY}` stands for a label in System Settings, such as `{ACCESSIBILITY_ADD_BYPASS}`. The guide replaces each key with the label in the language that System Settings shows. See `src/text.rs` for the keys.

`examples/demo.rs` has a complete host:

```sh
cargo run --example demo
```

## Examples

- `demo` opens System & App Protection Override and shows the card for 30 seconds. Set `GUIDE_DEMO_SECONDS` to change the time.
- `record` prints System Settings' windows each time they change. Use it to measure a new macOS version. Set `RECORD_IGNORE` to your app's name to leave out its own windows, and `RECORD_SHOTS` to a folder to save a screenshot at each change.

## Layout

The decision modules have no AppKit dependency, and their tests run on any platform:

- `pane`: which list holds a grant on each macOS version, and how to open it.
- `snapshot`: what System Settings shows, from its window frames.
- `steps` and `progress`: which steps the card lists, and which one the user is on.
- `layout`: where the card goes beside those windows.
- `text`: puts System Settings' labels into the host's text.

The `macos` module draws the card and the tray with AppKit, and runs them.

## License

MIT
