#!/bin/sh
# Builds the demo example as target/Demo.app and opens it. As an app, the demo
# has its own grant, so it can tell when the user allows it. Arguments go to
# the demo, such as `full-disk-access` or `screen-recording`.
set -e
cd "$(dirname "$0")/.."
cargo build --example demo
app=target/Demo.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/debug/examples/demo "$app/Contents/MacOS/demo"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>dev.ahonn.macos-permission-guide.demo</string>
  <key>CFBundleName</key><string>Demo</string>
  <key>CFBundleExecutable</key><string>demo</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app"
open -n "$app" --args "$@"
