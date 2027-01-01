#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$PWD/../../.pocketpane-tools/android-sdk}}"
if [[ -z "${JAVA_HOME:-}" && -x /opt/homebrew/opt/openjdk/bin/javac ]]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk
fi
if [[ -n "${JAVA_HOME:-}" ]]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
platform="$sdk/platforms/android-36/android.jar"
classes="$OUT_DIR/usb-classes"
mkdir -p "$classes"
javac --release 11 -classpath "$platform" -d "$classes" LauncherIcons.java
"$sdk/build-tools/36.0.0/d8" --lib "$platform" --min-api 30 --output "$OUT_DIR/launcher-icons.jar" "$classes/dev/pocketpane/usb/LauncherIcons.class"
