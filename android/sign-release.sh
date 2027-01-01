#!/bin/bash
# Called only by build-apk.sh --release. Never generate or downgrade a release identity.
set -euo pipefail
umask 077
signer=$1
input=$2
output=$3
key=${POCKETPANE_ANDROID_KEYSTORE:-$HOME/.tauri/pocketpane-release.p12}
proof=${POCKETPANE_ANDROID_LINEAGE:-$HOME/.tauri/pocketpane-signing.lineage}
legacy=9ae72ba17ef948eca639f513349c7b85f6cf6d507e621814c09d624948b326f9
release=971437ba22aa235ec7c165a08462c17dadcdd87f2becad23c007a6b9f96698ed
if [[ ! -f "$key" || -L "$key" || ! -f "$proof" || -L "$proof" ]]; then
  echo 'Missing secure release keystore or signing lineage. Refusing to sign.' >&2; exit 1
fi
repo=$(cd "$(dirname "$0")/.." && pwd -P)
key_dir=$(cd "$(dirname "$key")" && pwd -P)
if [[ "$key_dir/" == "$repo/"* || $(find "$key" -prune -type f -user "$(id -un)" -perm 600 -links 1 -print) != "$key" ]]; then
  echo 'Use a private, owner-only keystore (mode 600) outside the repository.' >&2; exit 1
fi
work=$(mktemp -d "$(dirname "$output")/.signing.XXXXXX")
trap 'rm -rf "$work"' EXIT
password() {
  if [[ -n "${POCKETPANE_ANDROID_KEYSTORE_PASSWORD:-}" ]]; then
    [[ ${#POCKETPANE_ANDROID_KEYSTORE_PASSWORD} -ge 24 ]] || return 1
    printf '%s\n' "$POCKETPANE_ANDROID_KEYSTORE_PASSWORD"
  else
    /usr/bin/security find-generic-password -s dev.pocketpane.signing.android -a release -w
  fi
}
# Supply the password on stdin, not the command line. All supported devices are API 30+.
password | "$signer" sign --ks "$key" --ks-key-alias pocketpane --ks-pass stdin \
  --lineage "$proof" --rotation-min-sdk-version 30 --debuggable-apk-permitted false \
  --v1-signing-enabled false --v2-signing-enabled false --v3-signing-enabled true \
  --v4-signing-enabled false --out "$work/verified.apk" "$input"
certs=$("$signer" verify --verbose --print-certs "$work/verified.apk")
history=$("$signer" lineage --in "$work/verified.apk" --print-certs)
# Check the actual APK, not just the input files. Preserve data, disallow rollback.
if [[ "$certs" != *"Signer #1 certificate SHA-256 digest: $release"* ||
      "$certs" != *'Number of signers: 1'* ||
      "$history" != *"Signer #1 in lineage certificate SHA-256 digest: $legacy"* ||
      "$history" != *"Signer #2 in lineage certificate SHA-256 digest: $release"* ||
      "$history" == *'Signer #3 in lineage'* || "$history" == *'Has installed data capability: false'* ]] ||
    grep -Eq 'Has rollback capability *: true' <<< "$history"; then
  echo 'Unexpected production certificate or signing history.' >&2; exit 1
fi
mv -f "$work/verified.apk" "$output"
