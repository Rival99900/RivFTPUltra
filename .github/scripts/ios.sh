#!/usr/bin/env bash
# Builds the iPhone app without an Apple account. The IPA is signed "ad hoc": SideStore, AltStore,
# Sideloadly and the others sign it again with the account of the person who installs it.
set -euo pipefail
cd "$(dirname "$0")/../.."
apple=src-tauri/gen/apple

rm -rf "$apple"
npx tauri ios init --ci
# The project comes with the icon of Tauri: ours takes its place. iPhones refuse transparency.
npx tauri icon src-tauri/icons/icon.png --ios-color '#0b2e3a'
git checkout -- src-tauri/icons src-tauri/gen/android 2> /dev/null || true

npx tauri ios build --ci --target aarch64 --no-sign
ipa="$(find "$apple/build" -name '*.ipa' | head -n 1)"
[ -n "$ipa" ] || { echo '::error::Tauri did not make the IPA'; exit 1; }

work="$(mktemp -d)"
unzip -q "$ipa" -d "$work"
app="$(find "$work/Payload" -maxdepth 1 -name '*.app')"

# What people would only notice once it is on their phone.
info() { /usr/libexec/PlistBuddy -c "Print $1" "$app/Info.plist"; }
lipo -info "$app/$(info CFBundleExecutable)" | grep -q arm64
info NSLocalNetworkUsageDescription
[ "$(info UIFileSharingEnabled)" = true ]
[ "$(info CFBundleShortVersionString)" = "$(jq -r .version package.json)" ]

rm -rf "$app/_CodeSignature" "$app/embedded.mobileprovision"
codesign --force --deep --sign - --timestamp=none "$app"
codesign --verify --strict "$app"
(cd "$work" && zip -qry app.ipa Payload)
node .github/scripts/release.mjs collect iPhone-iPad.ipa "$work/app.ipa"
