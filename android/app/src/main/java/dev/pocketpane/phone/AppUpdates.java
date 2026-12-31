package dev.pocketpane.phone;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.math.BigInteger;
import java.net.URL;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.Locale;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

final class AppUpdates {
    private static final String RELEASES = "https://github.com/1-DARK/PocketPane/releases/";
    private final Activity activity;
    private final PackageInfo installed;
    private final LinearLayout panel;
    private final TextView status;
    private final Button button;
    private Release offered;
    private boolean busy;
    private long nextCheck;

    AppUpdates(Activity activity, LinearLayout parent) {
        this.activity = activity;
        try {
            installed = activity.getPackageManager().getPackageInfo(activity.getPackageName(), PackageManager.GET_SIGNING_CERTIFICATES);
        } catch (PackageManager.NameNotFoundException missing) { throw new IllegalStateException(missing); }
        panel = new LinearLayout(activity);
        panel.setOrientation(LinearLayout.VERTICAL);
        status = new TextView(activity);
        status.setPadding(0, 32, 0, 12);
        panel.addView(status);
        button = new Button(activity);
        button.setAllCaps(false);
        button.setOnClickListener(v -> {
            if (busy || !idle()) return;
            if (offered == null) check(true);
            else install(offered);
        });
        panel.addView(button);
        parent.addView(panel);
        show("PocketPane " + installed.versionName);
    }

    private boolean idle() {
        return !activity.isDestroyed() && !activity.isFinishing() && activity.hasWindowFocus()
            && MacClient.INSTANCE.current() == null && !MacClient.INSTANCE.pairing();
    }
    void setVisible(boolean visible) { panel.setVisibility(visible ? View.VISIBLE : View.GONE); }
    void onResume() {
        if (!busy && offered == null && SystemClock.elapsedRealtime() >= nextCheck) check(false);
    }
    private void show(String message) {
        busy = false;
        status.setText(message);
        button.setEnabled(true);
        button.setText(offered == null ? "Check for updates" : "Update to " + offered.version);
    }
    private void check(boolean manual) {
        busy = true;
        button.setEnabled(false);
        nextCheck = SystemClock.elapsedRealtime() + 6 * 60 * 60 * 1000L;
        if (manual) status.setText("Checking GitHub…");
        new Thread(() -> {
            try {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                fetch("latest/download/latest.json", bytes, 65536);
                Release release = new Release(new JSONObject(bytes.toString("UTF-8")));
                activity.runOnUiThread(() -> {
                    if (release.code > installed.getLongVersionCode()) offered = release;
                    show(offered != null ? "A new version of PocketPane is available."
                        : manual ? "PocketPane is up to date." : "PocketPane " + installed.versionName);
                });
            } catch (Exception unavailable) {
                activity.runOnUiThread(() -> show(manual ? "Could not check GitHub. Try again later."
                    : "PocketPane " + installed.versionName));
            }
        }, "PocketPane update check").start();
    }

    private static final class Release {
        final String version, sha256;
        final long code;
        Release(JSONObject feed) throws Exception {
            version = feed.getString("version");
            JSONObject android = feed.getJSONObject("android");
            code = android.getLong("versionCode");
            sha256 = android.getString("sha256");
            if (!version.matches("[0-9]+\\.[0-9]+\\.[0-9]+") || code <= 0 || !sha256.matches("[0-9a-f]{64}"))
                throw new IOException("Invalid update metadata");
        }
    }

    private static void fetch(String path, OutputStream out, long limit) throws Exception {
        HttpsURLConnection connection = (HttpsURLConnection) new URL(RELEASES + path).openConnection();
        connection.setConnectTimeout(12000);
        connection.setReadTimeout(20000);
        connection.setUseCaches(false);
        connection.setRequestProperty("User-Agent", "PocketPane-Android");
        try {
            if (connection.getResponseCode() != 200 || connection.getContentLengthLong() > limit) throw new IOException();
            try (InputStream in = connection.getInputStream()) {
                byte[] buffer = new byte[16384];
                for (int n; (n = in.read(buffer)) != -1;) {
                    limit -= n;
                    if (limit < 0) throw new IOException();
                    out.write(buffer, 0, n);
                }
            }
        } finally { connection.disconnect(); }
    }

    private void install(Release release) {
        if (!activity.getPackageManager().canRequestPackageInstalls()) {
            show("Allow PocketPane to install updates in Android settings, then tap Update again.");
            try {
                activity.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + activity.getPackageName())));
            } catch (RuntimeException restricted) { show("Android blocked installation from this source."); }
            return;
        }
        busy = true;
        button.setEnabled(false);
        status.setText("Downloading and verifying PocketPane…");
        new Thread(() -> {
            File apk = null;
            try {
                apk = File.createTempFile("pocketpane-", ".apk", activity.getCacheDir());
                MessageDigest digest = MessageDigest.getInstance("SHA-256");
                try (OutputStream out = new java.security.DigestOutputStream(new FileOutputStream(apk), digest)) {
                    fetch("download/v" + release.version + "/PocketPane.apk", out, 64 * 1024 * 1024L);
                }
                if (!release.sha256.equals(String.format(Locale.ROOT, "%064x", new BigInteger(1, digest.digest()))))
                    throw new IOException("Invalid checksum");
                PackageInfo next = activity.getPackageManager().getPackageArchiveInfo(apk.getPath(), PackageManager.GET_SIGNING_CERTIFICATES);
                // The feed alone is not a trust anchor. Require the already installed signer.
                if (next == null || !installed.packageName.equals(next.packageName) || next.signingInfo == null
                        || installed.signingInfo == null || !release.version.equals(next.versionName)
                        || next.getLongVersionCode() != release.code || release.code <= installed.getLongVersionCode()
                        || !Arrays.equals(installed.signingInfo.getApkContentsSigners(), next.signingInfo.getApkContentsSigners()))
                    throw new SecurityException("Wrong application identity");
                stage(apk);
            } catch (Exception failed) {
                activity.runOnUiThread(() -> {
                    offered = null;
                    show("Could not download or verify this update. Check your connection and app signing source.");
                });
            } finally { if (apk != null) apk.delete(); }
        }, "PocketPane package download").start();
    }

    private void stage(File apk) throws Exception {
        PackageInstaller installer = activity.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(installed.packageName);
        if (Build.VERSION.SDK_INT >= 31) params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
        int id = installer.createSession(params);
        try (PackageInstaller.Session session = installer.openSession(id);
             InputStream in = new FileInputStream(apk);
             OutputStream out = session.openWrite("base.apk", 0, apk.length())) {
            byte[] buffer = new byte[16384];
            for (int n; (n = in.read(buffer)) != -1;) out.write(buffer, 0, n);
            session.fsync(out);
        } catch (Exception failure) { installer.abandonSession(id); throw failure; }
        activity.runOnUiThread(() -> {
            if (!idle()) {
                installer.abandonSession(id);
                show("Return to PocketPane and end mirroring before updating.");
                return;
            }
            try (PackageInstaller.Session session = installer.openSession(id)) {
                // Android fills in the result extras, so this explicit callback must be mutable.
                Intent callback = new Intent(activity, InstallResult.class);
                int flags = PendingIntent.FLAG_UPDATE_CURRENT;
                if (Build.VERSION.SDK_INT >= 31) flags |= PendingIntent.FLAG_MUTABLE;
                PendingIntent result = PendingIntent.getBroadcast(activity, id, callback, flags);
                session.commit(result.getIntentSender());
                show("Confirm the update in Android’s installer.");
            } catch (Exception failed) {
                installer.abandonSession(id);
                show("Could not start the Android installer.");
            }
        });
    }
}
