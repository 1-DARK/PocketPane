#!/bin/bash
set -euo pipefail

android_dir="$(cd "$(dirname "$0")" && pwd)"
project_dir="$(dirname "$android_dir")"
sdk_root="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$project_dir/.pocketpane-tools/android-sdk}}"
tools_dir="$sdk_root/build-tools/36.0.0"
android_jar="$sdk_root/platforms/android-36/android.jar"
build_dir="$android_dir/build"
src_dir="$android_dir/app/src/main"
apk="$build_dir/PocketPane.apk"

if [[ -z "${JAVA_HOME:-}" && -x /opt/homebrew/opt/openjdk/bin/javac ]]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk
fi
if [[ -n "${JAVA_HOME:-}" ]]; then
  export PATH="$JAVA_HOME/bin:$PATH"
fi

if [[ ! -f "$android_jar" || ! -x "$tools_dir/aapt2" ]]; then
  printf '%s\n' 'Set ANDROID_HOME to an SDK with Android Platform 36 and Build Tools 36.0.0.' >&2
  exit 1
fi

zxing="$build_dir/core-3.5.3.jar"
mkdir -p "$build_dir"
if [[ ! -f "$zxing" ]]; then
  curl -fsSL https://repo.maven.apache.org/maven2/com/google/zxing/core/3.5.3/core-3.5.3.jar -o "$zxing.tmp"
  mv "$zxing.tmp" "$zxing"
fi
printf '%s  %s\n' 8d8064c1636fdaef7189dd9055c7d59950a8940a12f2293956446ec3c109fd82 "$zxing" | shasum -a 256 -c -
rm -rf "$build_dir/classes" "$build_dir/dex"
mkdir -p "$build_dir/classes" "$build_dir/dex"
sources=("$src_dir"/java/dev/pocketpane/phone/*.java)
javac --release 11 -classpath "$android_jar:$zxing" -d "$build_dir/classes" "${sources[@]}"
jar cf "$build_dir/classes.jar" -C "$build_dir/classes" .
"$tools_dir/d8" --lib "$android_jar" --min-api 30 --output "$build_dir/dex" "$build_dir/classes.jar" "$zxing"

"$tools_dir/aapt2" compile --dir "$src_dir/res" -o "$build_dir/compiled.zip"
"$tools_dir/aapt2" link -I "$android_jar" --manifest "$src_dir/AndroidManifest.xml" \
  --version-code 6 --version-name 0.6.0 -o "$build_dir/resources.apk" "$build_dir/compiled.zip"
cp "$build_dir/resources.apk" "$build_dir/unsigned.apk"
(cd "$build_dir/dex" && zip -q -j "$build_dir/unsigned.apk" classes.dex)
"$tools_dir/zipalign" -f 4 "$build_dir/unsigned.apk" "$build_dir/aligned.apk"

keystore="${POCKETPANE_ANDROID_KEYSTORE:-$build_dir/debug.keystore}"
if [[ ! -f "$keystore" && -n "${POCKETPANE_ANDROID_KEYSTORE:-}" ]]; then
  echo "Missing signing keystore; refusing to create an incompatible update." >&2
  exit 1
fi
if [[ ! -f "$keystore" ]]; then
  keytool -genkeypair -keystore "$keystore" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=PocketPane Debug"
fi
"$tools_dir/apksigner" sign --ks "$keystore" --ks-pass pass:android \
  --ks-key-alias androiddebugkey --out "$apk" "$build_dir/aligned.apk"
"$tools_dir/apksigner" verify --verbose "$apk"
printf 'APK built at %s\n' "$apk"
