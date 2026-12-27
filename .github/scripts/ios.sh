#!/usr/bin/env bash
# Builds the iPhone app without an Apple account. The IPA is signed "ad hoc": SideStore, AltStore,
# Feather, LiveContainer, Sideloadly and the others sign it again with the account of the person who
# installs it.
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
plist="$app/Info.plist"
info() { /usr/libexec/PlistBuddy -c "Print $1" "$plist"; }
program="$app/$(info CFBundleExecutable)"

# The app needs no graphics chip of its own, and must not be refused for it.
/usr/libexec/PlistBuddy -c 'Delete UIRequiredDeviceCapabilities' "$plist"
/usr/libexec/PlistBuddy -c 'Add UIRequiredDeviceCapabilities array' "$plist"
/usr/libexec/PlistBuddy -c 'Add UIRequiredDeviceCapabilities:0 string arm64' "$plist"

# What people would only notice once it is on their phone.
lipo "$program" -verify_arch arm64
info NSLocalNetworkUsageDescription
[ "$(info CFBundleDisplayName)" = RivFTPUltra ]
[ "$(info UIFileSharingEnabled)" = true ]
[ "$(info CFBundleShortVersionString)" = "$(jq -r .version package.json)" ]

# Some tools that sign on the phone call an app damaged for a link, an empty folder, files from
# 1980, or pictures marked as programs.
[ -z "$(find "$work/Payload" -type l)" ] || { echo '::error::The app holds links'; exit 1; }
rm -rf "$app/_CodeSignature" "$app/embedded.mobileprovision"
find "$app" -type d -empty -delete
find "$app" -type d -exec chmod 755 {} +
find "$app" -type f -exec chmod 644 {} +
chmod 755 "$program"
find "$work/Payload" -exec touch {} +

codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"
(cd "$work" && zip -qry app.ipa Payload)

# The same library as LiveContainer reads the whole file, and the signature survives the trip.
again="$(mktemp -d)"
tar -xf "$work/app.ipa" -C "$again"
[ "$(find "$again" -maxdepth 2 -name '*.app' | wc -l | tr -d ' ')" = 1 ]
codesign --verify --strict "$again/Payload/$(basename "$app")"
codesign -dv "$again/Payload/$(basename "$app")" 2>&1 | grep -q 'Signature=adhoc'
node .github/scripts/release.mjs collect iPhone-iPad.ipa "$work/app.ipa"
