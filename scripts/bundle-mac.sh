#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-outputs}"
target="${CARGO_TARGET_DIR:-target}"
app="$out/Glance.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp assets/Info.plist "$app/Contents/Info.plist"
cp LICENSE assets/OFL.txt assets/THIRD-PARTY-NOTICES.txt docs/使用说明.md docs/Guide-*.md docs/START-HERE.html "$app/Contents/Resources/"
cp -R assets/*.lproj "$app/Contents/Resources/"
plutil -lint "$app/Contents/Resources/"*.lproj/InfoPlist.strings
plutil -lint "$app/Contents/Info.plist"
arm="$target/aarch64-apple-darwin/release/glance"
if [[ ! -x "$arm" ]]; then arm="$target/release/glance"; fi
intel="$target/x86_64-apple-darwin/release/glance"
binary="$app/Contents/MacOS/Glance"
lipo -create "$arm" "$intel" -output "$binary"
lipo "$binary" -verify_arch arm64 x86_64
cp assets/Glance.icns "$app/Contents/Resources/Glance.icns"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
# Do not publish local extended attributes, Finder data or access lists.
ditto -c -k --keepParent --norsrc --noextattr --noacl "$app" "$out/Glance-macOS-Universal.zip"
python3 scripts/zip-utf8.py "$out/Glance-macOS-Universal.zip"
python3 -m scripts.glance_tools.release.dmg "$out"
