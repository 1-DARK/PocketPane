package dev.pocketpane.phone;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.media.projection.MediaProjectionManager;
import android.os.Bundle;
import android.text.InputFilter;
import android.text.InputType;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

public final class MainActivity extends Activity {
    private static final int SHARE = 15, SCAN = 16, CAMERA = 17;
    private final MacClient client = MacClient.INSTANCE;
    private TextView status;
    private LinearLayout layout, devices;
    private EditText code;
    private Button approve, control, setup, decline, scan, verify, cancel, appearance;
    private static final String[] THEMES = {"System", "Light", "Dark"};
    private int themeChoice;
    private MacClient.Session requested;
    private String scannedQr;
    private AppUpdates updates;

    @Override protected void attachBaseContext(Context base) {
        super.attachBaseContext(base);
        themeChoice = base.getSharedPreferences("appearance", MODE_PRIVATE).getInt("theme", 0);
        if (themeChoice == 1 || themeChoice == 2) {
            Configuration override = new Configuration();
            override.uiMode = themeChoice == 2 ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO;
            applyOverrideConfiguration(override);
        } else themeChoice = 0;
    }

    private void chooseTheme() {
        new AlertDialog.Builder(this).setTitle("Appearance")
            .setSingleChoiceItems(THEMES, themeChoice, (dialog, choice) -> {
                dialog.dismiss();
                if (choice == themeChoice) return;
                getSharedPreferences("appearance", MODE_PRIVATE).edit().putInt("theme", choice).apply();
                recreate();
            }).setNegativeButton("Cancel", null).show();
    }

    @Override public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        requested = (MacClient.Session) getLastNonConfigurationInstance();
        ScrollView scroll = new ScrollView(this);
        layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(dp(24), dp(54), dp(24), dp(36));
        scroll.setFillViewport(true);
        scroll.addView(layout);
        label("PocketPane", 31);
        status = label("", 17);
        code = new EditText(this);
        code.setInputType(InputType.TYPE_CLASS_NUMBER);
        code.setFilters(new InputFilter[]{new InputFilter.LengthFilter(6)});
        code.setHint("6-digit code");
        code.setSaveEnabled(false);
        layout.addView(code);
        verify = button(layout, "Verify and pair", v -> {
            String value = code.getText().toString();
            if (!value.matches("[0-9]{6}")) { code.setError("Enter all six digits"); return; }
            client.submit(value);
            code.setText("");
        });
        cancel = button(layout, "Cancel pairing", v -> client.cancel());
        approve = button(layout, "Share screen · view only", v -> requestSharing(false));
        control = button(layout, "Share screen and allow control", v -> {
            MacClient.Session request = client.current();
            if (request == null) return;
            new AlertDialog.Builder(this).setTitle("Allow Mac · " + request.pin.substring(0,8) + " to control this session?")
                .setMessage("This Mac will see your entire screen and app list. It can open apps, tap, swipe and type as you. Only allow a Mac you trust. Stop sharing to end control.")
                .setNegativeButton("Cancel", null).setPositiveButton("Continue", (d, which) -> {
                    if (client.current() == request && RemoteControl.available()) requestSharing(true);
                }).show();
        });
        setup = button(layout, "Set up optional Mac controls", v -> new AlertDialog.Builder(this)
            .setTitle("Enable PocketPane controls?")
            .setMessage("In Accessibility settings, enable PocketPane controls to allow taps, swipes and typing from your Mac. You still choose whether to allow control for each share. View-only sharing needs no setup.")
            .setNegativeButton("Cancel", null).setPositiveButton("Open settings", (d, which) ->
                startActivity(new Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))).show());
        decline = button(layout, "Decline", v -> {
            MacClient.Session session = client.current();
            if (session != null) session.finish(session.sharing ? 3 : 2);
        });
        scan = button(layout, "Scan QR code", v -> {
            if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) scan();
            else requestPermissions(new String[]{Manifest.permission.CAMERA}, CAMERA);
        });
        label("My devices", 21);
        devices = new LinearLayout(this);
        devices.setOrientation(LinearLayout.VERTICAL);
        layout.addView(devices);
        appearance = button(layout, "Appearance · " + THEMES[themeChoice], v -> chooseTheme());
        updates = new AppUpdates(this, layout);
        setContentView(scroll);
    }
    private TextView label(String text, int size) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextSize(size);
        view.setPadding(0, dp(16), 0, dp(14));
        layout.addView(view);
        return view;
    }
    private Button button(LinearLayout parent, String text, View.OnClickListener action) {
        Button view = new Button(this);
        view.setAllCaps(false);
        view.setText(text);
        view.setOnClickListener(action);
        parent.addView(view);
        return view;
    }
    @Override protected void onStart() { super.onStart(); client.start(this, this::render); render(); }
    @Override protected void onResume() {
        super.onResume();
        updates.onResume();
        render();
        if (scannedQr != null) {
            client.pair(scannedQr);
            scannedQr = null;
        }
    }
    @Override public Object onRetainNonConfigurationInstance() { return requested; }
    @Override protected void onStop() {
        // A theme change recreates this activity, not the paired connection.
        if (!isChangingConfigurations()) client.stop();
        super.onStop();
    }
    private void scan() { startActivityForResult(new Intent(this, ScanActivity.class), SCAN); }
    @Override public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        if (request != CAMERA) return;
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) scan();
        else Toast.makeText(this, "Allow camera access to scan the Mac’s QR code.", Toast.LENGTH_LONG).show();
    }
    private void render() {
        MacClient.Session session = client.current();
        boolean pending = session != null && !session.sharing;
        boolean idle = session == null && !client.pairing();
        updates.setVisible(idle);
        appearance.setVisibility(idle ? View.VISIBLE : View.GONE);
        scan.setVisibility(idle ? View.VISIBLE : View.GONE);
        code.setVisibility(client.needsCode() ? View.VISIBLE : View.GONE);
        verify.setVisibility(code.getVisibility());
        if (!client.needsCode()) code.setText("");
        cancel.setVisibility(client.pairing() ? View.VISIBLE : View.GONE);
        approve.setVisibility(pending ? View.VISIBLE : View.GONE);
        approve.setEnabled(requested == null);
        control.setVisibility(pending && RemoteControl.available() ? View.VISIBLE : View.GONE);
        control.setEnabled(requested == null);
        setup.setVisibility((idle || pending) && !RemoteControl.available() ? View.VISIBLE : View.GONE);
        decline.setVisibility(session == null ? View.GONE : View.VISIBLE);
        decline.setText(pending ? "Decline" : "Stop sharing");
        status.setText(session == null ? client.status() : pending
            ? "Mac · " + session.pin.substring(0,8) + " wants to view your screen. Only approve a request you started."
            : (session.allowControl ? "Sharing with control · " : "Sharing view only · ") + session.pin.substring(0,8));
        devices.removeAllViews();
        for (String pin : client.devices()) {
            String name = "Mac · " + pin.substring(0,8);
            LinearLayout row = new LinearLayout(this);
            Button select = button(row, name + (pin.equals(client.selectedPin()) ? "  ✓" : ""), v -> client.select(pin, null));
            select.setLayoutParams(new LinearLayout.LayoutParams(0, -2, 1));
            select.setEnabled(idle && !pin.equals(client.selectedPin()));
            button(row, "Forget", v -> new AlertDialog.Builder(this).setTitle("Forget " + name + "?")
                .setMessage("You’ll need to scan a new QR code to reconnect.")
                .setNegativeButton("Cancel", null).setPositiveButton("Forget", (dialog, which) -> client.forget(pin)).show())
                .setEnabled(idle);
            devices.addView(row);
        }
    }
    private void requestSharing(boolean allowControl) {
        requested = client.current();
        if (requested == null || requested.sharing) { requested = null; return; }
        MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
        requested.allowControl = allowControl;
        Intent consent = allowControl && android.os.Build.VERSION.SDK_INT >= 34
            ? manager.createScreenCaptureIntent(android.media.projection.MediaProjectionConfig.createConfigForDefaultDisplay())
            : manager.createScreenCaptureIntent();
        startActivityForResult(consent, SHARE);
        render();
    }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == SCAN) {
            if (result == RESULT_OK && data != null) scannedQr = data.getStringExtra("qr");
            return;
        }
        if (request != SHARE) return;
        MacClient.Session session = requested;
        requested = null;
        if (session == null || client.current() != session) { render(); return; }
        if (result != RESULT_OK || data == null) { session.finish(2); return; }
        try { ScreenService.start(this, session, result, data); }
        catch (RuntimeException failure) { session.finish(3); }
        render();
    }
    private int dp(int pixels) { return Math.round(pixels * getResources().getDisplayMetrics().density); }
}
