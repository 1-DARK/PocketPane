# Releasing PocketPane

## Signing credentials

Keep signing files outside the repository and back them up in secure offline storage:

| File | Purpose |
| --- | --- |
| `~/.tauri/pocketpane.key` | Mac updater signature |
| `~/.tauri/pocketpane-release.p12` | Android production key |
| `~/.tauri/pocketpane-signing.lineage` | Android rotation proof |
| `~/.tauri/pocketpane-android.keystore` | Legacy Android key, recovery only |

Back up the `release` and `legacy` Keychain items under `dev.pocketpane.signing.android` separately in a secure password manager. Never commit signing files or passwords. Retire older unprotected backups.

## Build and publish

1. Bump the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, and `android/build-apk.sh`. Increment the Android version code and update the README links.
2. Run `npm ci` and `npm run package:release` on an Apple Silicon Mac. The script checks the Android production certificate and rotation history and verifies the Mac updater signature. Android release signing uses Keychain by default; secure build environments may supply `POCKETPANE_ANDROID_KEYSTORE`, `POCKETPANE_ANDROID_LINEAGE`, and `POCKETPANE_ANDROID_KEYSTORE_PASSWORD` instead.
3. Test USB sessions and mirroring on hardware, including pairing, input, lock behavior, and revocation. Test an in-place Android upgrade from the previous version, including saved pairings, and investigate any Play Protect warning. Test Mac updates from the previous release.
4. Publish all four files from `release/vX.Y.Z/`: `PocketPane.apk`, `PocketPane-macOS-arm64.zip`, `PocketPane.app.tar.gz`, and `latest.json`. The ZIP is for manual installation. The tarball and manifest support the updater.
5. Verify the public downloads and the [latest updater feed](https://github.com/1-DARK/PocketPane/releases/latest/download/latest.json). Do not rename or replace published assets.
