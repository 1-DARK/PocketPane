package dev.pocketpane.phone;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.SystemClock;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URL;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

/** Check for releases only. PocketPane never downloads, stages or installs an APK. */
final class AppUpdates {
    private static final String RELEASES = "https://github.com/1-DARK/PocketPane/releases/";
    private final Activity activity;
    private final PackageInfo installed;
    private final LinearLayout panel;
    private final TextView status;
    private final Button button;
    private String offered;
    private boolean busy;
    private long nextCheck;

    AppUpdates(Activity activity, LinearLayout parent, PaneUi ui) {
        this.activity = activity;
        try {
            installed = activity.getPackageManager().getPackageInfo(activity.getPackageName(), 0);
        } catch (PackageManager.NameNotFoundException missing) { throw new IllegalStateException(missing); }
        panel = new LinearLayout(activity);
        panel.setOrientation(LinearLayout.VERTICAL);
        status = ui.text(panel, "", 14, activity.getColor(R.color.muted), 14, false);
        status.setGravity(android.view.Gravity.CENTER);
        button = ui.button(panel, "Check for updates", v -> {
            if (busy || !activity.hasWindowFocus() || MacClient.INSTANCE.current() != null
                    || MacClient.INSTANCE.pairing()) return;
            if (offered == null) { check(true); return; }
            try {
                // Only a validated numeric version enters the official release page URL.
                activity.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(RELEASES + "tag/v" + offered)));
            } catch (RuntimeException unavailable) { show("Could not open GitHub. Check your browser."); }
        });
        parent.addView(panel);
        show("PocketPane " + installed.versionName);
    }
    void setVisible(boolean visible) { panel.setVisibility(visible ? View.VISIBLE : View.GONE); }
    void onResume() {
        if (!busy && offered == null && SystemClock.elapsedRealtime() >= nextCheck) check(false);
    }
    private void show(String message) {
        busy = false;
        status.setText(message);
        button.setEnabled(true);
        button.setText(offered == null ? "Check for updates" : "View " + offered + " on GitHub");
    }
    private void check(boolean manual) {
        busy = true;
        button.setEnabled(false);
        nextCheck = SystemClock.elapsedRealtime() + 6 * 60 * 60 * 1000L;
        if (manual) status.setText("Checking GitHub…");
        new Thread(() -> {
            try {
                JSONObject feed = latest();
                String version = feed.getString("version");
                long code = feed.getJSONObject("android").getLong("versionCode");
                if (!version.matches("[0-9]{1,9}\\.[0-9]{1,9}\\.[0-9]{1,9}") || code <= 0) throw new IOException();
                activity.runOnUiThread(() -> {
                    if (code > installed.getLongVersionCode()) offered = version;
                    show(offered != null ? "Update available. Stop if Play Protect warns you."
                        : manual ? "PocketPane is up to date." : "PocketPane " + installed.versionName);
                });
            } catch (Exception unavailable) {
                activity.runOnUiThread(() -> show(manual ? "Could not check GitHub. Try again later."
                    : "PocketPane " + installed.versionName));
            }
        }, "PocketPane update check").start();
    }

    private static JSONObject latest() throws Exception {
        HttpsURLConnection connection = (HttpsURLConnection) new URL(RELEASES + "latest/download/latest.json").openConnection();
        connection.setConnectTimeout(12000);
        connection.setReadTimeout(20000);
        connection.setUseCaches(false);
        connection.setRequestProperty("User-Agent", "PocketPane-Android");
        try {
            if (connection.getResponseCode() != 200 || connection.getContentLengthLong() > 65536) throw new IOException();
            try (InputStream in = connection.getInputStream()) {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                byte[] buffer = new byte[4096];
                for (int n; (n = in.read(buffer)) != -1;) {
                    if (bytes.size() + n > 65536) throw new IOException();
                    bytes.write(buffer, 0, n);
                }
                return new JSONObject(bytes.toString("UTF-8"));
            }
        } finally { connection.disconnect(); }
    }
}
