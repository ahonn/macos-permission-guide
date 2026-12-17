# macos-permission-guide

[![CI](https://github.com/ahonn/macos-permission-guide/actions/workflows/ci.yml/badge.svg)](https://github.com/ahonn/macos-permission-guide/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

An on-screen guide that walks users through granting a macOS privacy permission in System Settings.

<table>
  <tr>
    <th>macOS 27.0</th>
    <th>macOS 27.3</th>
  </tr>
  <tr>
    <td><img src="docs/demo-27.0.gif" width="400" alt="Dragging Demo into the Device Control and Data Access list on macOS 27.0"></td>
    <td><img src="docs/demo-27.3.gif" width="400" alt="The tray following each step of adding Demo to System &amp; App Protection Override on macOS 27.3"></td>
  </tr>
</table>

## Supported flows

| Permission | Pane | Before macOS 27.3 | macOS 27.3+ |
|---|---|---|---|
| Control other apps | `Pane::control_apps(os)` | Drag the app into the list | + flow, from the list's menu |
| Full Disk Access | `Pane::full_disk_access(os)` | Drag the app into the list | + flow, from a file picker |
| Screen Recording | `Pane::screen_recording(os)` | Drag the app into the list | Turn on the app's switch |

Requires macOS 13 or later and Rust 1.87 or later. From macOS 27.3, request the permission before you open the list, so that macOS lists your app: `macos::trust::is_trusted(true, ..)` for controlling other apps, `CGRequestScreenCaptureAccess()` for Screen Recording.

## Installation

```toml
[target.'cfg(target_os = "macos")'.dependencies]
macos-permission-guide = { git = "https://github.com/ahonn/macos-permission-guide" }
```

## Usage

```rust
use macos_permission_guide::{
    macos::{os_version, settings},
    Grant, GuideEvents, GuideSpec, GuideStrings, Pane, PermissionGuide, Step,
};

struct Events;

impl GuideEvents for Events {
    fn on_grant(&self, grant: Grant) {
        // The guide closes itself once `grant.is_done()`.
    }
}

let pane = Pane::control_apps(os_version());
settings::open(pane);

let guide = PermissionGuide::show(
    mtm,
    GuideSpec {
        pane,
        is_granted: Box::new(|| Grant::Missing), // your own check
        strings: GuideStrings {
            title: "Allow MyApp in {ACCESSIBILITY}".into(),
            partial: "MyApp cannot control other apps yet.".into(),
            close: "Close".into(),
            reason: Box::new(|_| None),
            step: Box::new(|step| match step {
                Step::DragApp => "Drag MyApp into the list above.".into(),
                Step::AddApp => "Click + below the list.".into(),
                _ => String::new(),
            }),
        },
    },
    Events,
);
// Dropping `guide` closes it.
```

`{KEY}` placeholders are replaced with System Settings' own localized labels. See [`src/text.rs`](src/text.rs) for the keys.

## Examples

```sh
cargo run --example demo     # show the guide for the running macOS
cargo run --example demo -- full-disk-access    # or screen-recording
./scripts/demo-app.sh        # the same, as Demo.app, so it can detect the grant
cargo run --example record   # log System Settings' windows while you walk through a grant
```

## Notes

- The guide reads only window frames, so it needs no Screen Recording permission.
- `macos::probe` checks Full Disk Access and Screen Recording without a prompt. `macos::trust` checks control of other apps.
- System Settings ignores the drop when the app is in `/private/tmp`, or when two copies share a bundle identifier.

## License

[MIT](LICENSE)
