#!/bin/bash
# Build locally. Do not publish until every artifact is present and verified.
set -euo pipefail
cd "$(dirname "$0")/.."
export TAURI_SIGNING_PRIVATE_KEY="${TAURI_SIGNING_PRIVATE_KEY:-$HOME/.tauri/pocketpane.key}"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
if [[ ! -f "$TAURI_SIGNING_PRIVATE_KEY" ]]; then
  echo 'Original Mac updater signing key required. See README.md.' >&2
  exit 1
fi
if [[ -z "${JAVA_HOME:-}" && -x /opt/homebrew/opt/openjdk/bin/javac ]]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk
fi
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$PWD/.pocketpane-tools/android-sdk}}"
tools="$sdk/build-tools/36.0.0"
version=$(node -p 'require("./package.json").version')
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
# The Android signing step validates both the production signer and the rotation proof.
./android/build-apk.sh --release
unset POCKETPANE_ANDROID_KEYSTORE_PASSWORD
apk=android/build/PocketPane.apk
info=$("$tools/aapt2" dump badging "$apk" | grep '^package:')
[[ "$info" == *"name='dev.pocketpane.phone'"* && "$info" == *"versionName='$version'"* ]] || { echo 'Android package or version mismatch.' >&2; exit 1; }
code=$(printf '%s' "$info" | cut -d "'" -f 4)
[[ "$code" =~ ^[1-9][0-9]*$ ]] || exit 1
npm run tauri -- build --target aarch64-apple-darwin --config '{"bundle":{"createUpdaterArtifacts":true}}'
mac=src-tauri/target/aarch64-apple-darwin/release/bundle/macos/PocketPane.app
codesign --verify --deep --strict "$mac"
[[ $(lipo -archs "$mac/Contents/MacOS/pocketpane") == arm64 ]]
[[ $(plutil -extract CFBundleShortVersionString raw "$mac/Contents/Info.plist") == "$version" ]]
mkdir -p release
out=$(mktemp -d release/.staging.XXXXXX)
trap 'rm -rf "$out"' EXIT
cp "$apk" "$mac.tar.gz" "$out/"
ditto -c -k --sequesterRsrc --keepParent "$mac" "$out/PocketPane-macOS-arm64.zip"
unzip -tq "$out/PocketPane-macOS-arm64.zip"
node --input-type=commonjs - "$out" "$version" "$code" "$mac.tar.gz.sig" <<'NODE'
const fs = require('node:fs');
const crypto = require('node:crypto');
const [dir, version, code, sig] = process.argv.slice(2);
const sha256 = crypto.createHash('sha256').update(fs.readFileSync(`${dir}/PocketPane.apk`)).digest('hex');
const feed = {
  version,
  android: { versionCode: Number(code), sha256 },
  platforms: { 'darwin-aarch64': {
    url: `https://github.com/1-DARK/PocketPane/releases/download/v${version}/PocketPane.app.tar.gz`,
    signature: fs.readFileSync(sig, 'utf8').trim()
  } }
};
fs.writeFileSync(`${dir}/latest.json`, JSON.stringify(feed, null, 2) + '\n');
NODE
POCKETPANE_RELEASE_DIR="$PWD/$out" cargo test --locked --manifest-path src-tauri/Cargo.toml updates::tests::verify_packaged_release -- --ignored --exact
mkdir -p "release/v$version"
mv "$out"/* "release/v$version/"
echo "Verified release/v$version. Upload all four files to GitHub release v$version."
