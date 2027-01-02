#!/bin/bash
set -euo pipefail
umask 077
case "${1:-}" in ''|--release) ;; *) echo 'Usage: build-apk.sh [--release]' >&2; exit 2;; esac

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
"$tools_dir/aapt2" compile --dir "$src_dir/res" -o "$build_dir/compiled.zip"
"$tools_dir/aapt2" link -I "$android_jar" --manifest "$src_dir/AndroidManifest.xml" \
  --java "$build_dir/generated" --version-code 15 --version-name 0.10.2 -o "$build_dir/resources.apk" "$build_dir/compiled.zip"
sources=("$src_dir"/java/dev/pocketpane/phone/*.java "$build_dir/generated/dev/pocketpane/phone/R.java")
javac --release 11 -classpath "$android_jar:$zxing" -d "$build_dir/classes" "${sources[@]}"
# Keep host-only policy checks out of the packaged DEX.
mkdir -p "$build_dir/tests"
javac --release 11 -classpath "$build_dir/classes:$android_jar" -d "$build_dir/tests" "$android_dir/tests/SecurityPolicyTest.java"
java -classpath "$build_dir/tests:$build_dir/classes:$android_jar" dev.pocketpane.phone.SecurityPolicyTest
jar cf "$build_dir/classes.jar" -C "$build_dir/classes" .
"$tools_dir/d8" --lib "$android_jar" --min-api 30 --output "$build_dir/dex" "$build_dir/classes.jar" "$zxing"

cp "$build_dir/resources.apk" "$build_dir/unsigned.apk"
(cd "$build_dir/dex" && zip -q -j "$build_dir/unsigned.apk" classes.dex)
"$tools_dir/zipalign" -f 4 "$build_dir/unsigned.apk" "$build_dir/aligned.apk"

permissions=$("$tools_dir/aapt2" dump permissions "$build_dir/aligned.apk")
if [[ "$permissions" == *INSTALL_PACKAGES* ]]; then
  echo 'PocketPane must not request installer privileges.' >&2; exit 1
fi
if [[ "${1:-}" != --release ]]; then
  printf 'Unsigned development APK: %s/aligned.apk (not for distribution)\n' "$build_dir"
  exit 0
fi
bash "$android_dir/sign-release.sh" "$tools_dir/apksigner" "$build_dir/aligned.apk" "$apk"
printf 'Verified release APK: %s\n' "$apk"
