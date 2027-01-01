package dev.pocketpane.phone;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.view.Gravity;
import android.view.WindowInsets;
import android.widget.ImageView;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.media.projection.MediaProjectionManager;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.text.InputFilter;
import android.text.InputType;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

public final class MainActivity extends Activity {
    private static final int SHARE = 15, SCAN = 16, CAMERA = 17;
    private final MacClient client = MacClient.INSTANCE;
    private PaneUi ui;
    private TextView status, heading, devicesTitle, settingsTitle;
    private LinearLayout devices, settings;
    private EditText code;
    private Button approve, control, setup, decline, scan, verify, cancel;
    private static final String[] THEMES = {"System", "Light", "Dark"};
    private int themeChoice;
    private MacClient.Session requested;
    private MacClient.Session authenticating;
    private CancellationSignal authSignal;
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
        SecurityPolicy.protectWindow(getWindow());
        requested = (MacClient.Session) getLastNonConfigurationInstance();
        ScrollView scroll = new ScrollView(this);
        ui = new PaneUi(this);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        getWindow().setDecorFitsSystemWindows(false);
        scroll.setOnApplyWindowInsetsListener((view, insets) -> {
            android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.systemBars()
                | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            view.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            return insets;
        });
        layout.setPadding(ui.dp(20), ui.dp(18), ui.dp(20), ui.dp(28));
        scroll.setFillViewport(true);
        scroll.addView(layout);
        LinearLayout brand = new LinearLayout(this);
        brand.setGravity(Gravity.CENTER_VERTICAL);
        layout.addView(brand);
        ImageView icon = new ImageView(this);
        icon.setImageResource(R.mipmap.ic_launcher);
        brand.addView(icon, ui.dp(40), ui.dp(40));
        ui.text(brand, "PocketPane", 21, getColor(R.color.ink), 0, true).setPadding(ui.dp(10), 0, 0, 0);
        LinearLayout sessionCard = ui.card(layout, true);
        ui.text(sessionCard, "SCREEN MIRRORING", 12, 0xffa6ffe7, 0, true).setLetterSpacing(.10f);
        heading = ui.text(sessionCard, "", 25, Color.WHITE, 8, true);
        status = ui.text(sessionCard, "", 15, 0xffe6efff, 6, false);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        code = new EditText(this);
        code.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        code.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        code.setImportantForContentCapture(View.IMPORTANT_FOR_CONTENT_CAPTURE_NO);
        code.setFilters(new InputFilter[]{new InputFilter.LengthFilter(6)});
        code.setHint("6-digit code");
        code.setSaveEnabled(false);
        code.setTextColor(Color.WHITE);
        code.setHintTextColor(0xffd4e0ff);
        code.setBackgroundTintList(android.content.res.ColorStateList.valueOf(0xffa6ffe7));
        code.setGravity(Gravity.CENTER);
        code.setTextSize(21);
        code.setLetterSpacing(.14f);
        sessionCard.addView(code, ui.space(10));
        verify = ui.button(sessionCard, "Verify and pair", v -> {
            String value = code.getText().toString();
            if (!value.matches("[0-9]{6}")) { code.setError("Enter all six digits"); return; }
            client.submit(value);
            code.setText("");
        });
        cancel = ui.button(sessionCard, "Cancel pairing", v -> client.cancel());
        approve = ui.button(sessionCard, "Share screen · view only", v -> requestSharing(client.current(), false));
        control = ui.button(sessionCard, "Share screen and allow control", v -> {
            MacClient.Session request = client.current();
            if (request == null) return;
            AlertDialog dialog = new AlertDialog.Builder(this).setTitle("Allow Mac · " + request.pin.substring(0,8) + " to control this session?")
                .setMessage("This Mac will see your entire screen and app list. It can open apps, tap, swipe and type as you. Only allow a Mac you trust. Stop sharing to end control.")
                .setNegativeButton("Cancel", null).setPositiveButton("Verify identity", (d, which) -> verifyControl(request)).create();
            SecurityPolicy.protectWindow(dialog.getWindow());
            dialog.show();
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).setFilterTouchesWhenObscured(true);
        });
        setup = ui.button(layout, "Set up optional Mac controls", v -> new AlertDialog.Builder(this)
            .setTitle("Enable PocketPane controls?")
            .setMessage("In Accessibility settings, enable PocketPane controls to allow taps, swipes and typing from your Mac. You still choose whether to allow control for each share. View-only sharing needs no setup.")
            .setNegativeButton("Cancel", null).setPositiveButton("Open settings", (d, which) ->
                startActivity(new Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))).show());
        decline = ui.button(sessionCard, "Decline", v -> {
            MacClient.Session session = client.current();
            if (session != null) session.finish(session.sharing ? 3 : 2);
        });
        scan = ui.button(sessionCard, "Scan QR code", v -> {
            if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) scan();
            else requestPermissions(new String[]{Manifest.permission.CAMERA}, CAMERA);
        });
        for (Button primary : new Button[]{scan, verify, approve}) {
            ui.style(primary, Color.WHITE, 0xff193993);
            primary.setLayoutParams(ui.space(16));
        }
        ui.style(control, 0xff203e9b, Color.WHITE);
        ui.style(cancel, 0xff203e9b, Color.WHITE);
        ui.style(decline, 0xffffe7ed, 0xff98243d);
        devicesTitle = ui.text(layout, "Paired Macs", 19, getColor(R.color.ink), 22, true);
        devices = ui.card(layout, false);
        settingsTitle = ui.text(layout, "Settings", 19, getColor(R.color.ink), 22, true);
        settings = ui.card(layout, false);
        ui.button(settings, "Appearance · " + THEMES[themeChoice], v -> chooseTheme()).setLayoutParams(ui.space(0));
        updates = new AppUpdates(this, settings, ui);
        setContentView(scroll);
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
    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        int obscured = MotionEvent.FLAG_WINDOW_IS_OBSCURED | MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED;
        if ((event.getFlags() & obscured) != 0) return false;
        return super.dispatchTouchEvent(event);
    }
    @Override protected void onDestroy() {
        cancelAuthentication();
        super.onDestroy();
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
        if (authenticating != null && authenticating != session) cancelAuthentication();
        // Protect QR/OTP, approvals and saved devices without blacking out a live mirror.
        if (session != null && session.sharing) {
            devices.setVisibility(View.GONE);
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
        } else {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            devices.setVisibility(View.VISIBLE);
        }
        updates.setVisible(idle);
        settings.setVisibility(idle ? View.VISIBLE : View.GONE);
        settingsTitle.setVisibility(settings.getVisibility());
        devicesTitle.setVisibility(devices.getVisibility());
        heading.setText(pending ? "Sharing request" : session != null ? "Sharing your screen"
            : client.needsCode() ? "Verify your Mac" : client.pairing() ? "Pairing…"
            : client.selectedPin().isEmpty() ? "Pair your Mac" : "Mac connection");
        scan.setVisibility(idle ? View.VISIBLE : View.GONE);
        code.setVisibility(client.needsCode() ? View.VISIBLE : View.GONE);
        verify.setVisibility(code.getVisibility());
        if (!client.needsCode()) code.setText("");
        cancel.setVisibility(client.pairing() ? View.VISIBLE : View.GONE);
        approve.setVisibility(pending ? View.VISIBLE : View.GONE);
        approve.setEnabled(requested == null && authenticating == null);
        control.setVisibility(pending && RemoteControl.available() ? View.VISIBLE : View.GONE);
        control.setEnabled(requested == null && authenticating == null);
        setup.setVisibility((idle || pending) && !RemoteControl.available() ? View.VISIBLE : View.GONE);
        decline.setVisibility(session == null ? View.GONE : View.VISIBLE);
        decline.setText(pending ? "Decline" : "Stop sharing");
        status.setText(session == null ? client.status() : pending
            ? "Mac · " + session.pin.substring(0,8) + " wants to view your screen. Only approve a request you started."
            : (session.allowControl ? "Sharing with control · " : "Sharing view only · ") + session.pin.substring(0,8));
        devices.removeAllViews();
        if (devices.getVisibility() == View.GONE) return;
        java.util.Set<String> saved = client.devices();
        if (saved.isEmpty()) {
            ui.text(devices, "No paired Macs yet", 16, getColor(R.color.ink), 0, true);
            ui.text(devices, "Connect both devices to the same Wi-Fi or hotspot to pair.", 14, getColor(R.color.muted), 4, false);
        }
        for (String pin : saved) {
            String name = "Mac · " + pin.substring(0,8);
            LinearLayout row = new LinearLayout(this);
            row.setGravity(Gravity.CENTER_VERTICAL);
            Button select = ui.button(row, name + (pin.equals(client.selectedPin()) ? "  ✓" : ""), v -> client.select(pin, null));
            select.setLayoutParams(new LinearLayout.LayoutParams(0, -2, 1));
            select.setEnabled(idle && !pin.equals(client.selectedPin()));
            Button forget = ui.button(row, "Forget", v -> new AlertDialog.Builder(this).setTitle("Forget " + name + "?")
                .setMessage("You’ll need to scan a new QR code to reconnect.")
                .setNegativeButton("Cancel", null).setPositiveButton("Forget", (dialog, which) -> client.forget(pin)).show());
            forget.setLayoutParams(new LinearLayout.LayoutParams(-2, -2));
            ui.style(forget, Color.TRANSPARENT, getColor(R.color.danger));
            forget.setEnabled(idle);
            devices.addView(row, ui.space(devices.getChildCount() == 0 ? 0 : 8));
        }
    }
    private void cancelAuthentication() {
        CancellationSignal signal = authSignal;
        authSignal = null;
        authenticating = null;
        if (signal != null) signal.cancel();
    }
    private void verifyControl(MacClient.Session request) {
        if (request != client.current() || request.sharing || requested != null || authSignal != null
                || !RemoteControl.available() || !SecurityPolicy.unlocked(this)) return;
        int methods = BiometricManager.Authenticators.BIOMETRIC_STRONG | BiometricManager.Authenticators.DEVICE_CREDENTIAL;
        if (getSystemService(BiometricManager.class).canAuthenticate(methods) != BiometricManager.BIOMETRIC_SUCCESS) {
            Toast.makeText(this, "Set a secure phone screen lock to allow control. View-only sharing is still available.", Toast.LENGTH_LONG).show();
            return;
        }
        CancellationSignal signal = new CancellationSignal();
        authSignal = signal;
        authenticating = request;
        render();
        new BiometricPrompt.Builder(this).setTitle("Allow PocketPane control")
            .setSubtitle("Mac · " + request.pin.substring(0,8) + " · this session only")
            .setAllowedAuthenticators(methods).build().authenticate(signal, getMainExecutor(),
                new BiometricPrompt.AuthenticationCallback() {
                    @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult result) {
                        if (authSignal != signal || isFinishing() || isDestroyed()) return;
                        authSignal = null;
                        authenticating = null;
                        requestSharing(request, true);
                        render();
                    }
                    @Override public void onAuthenticationError(int error, CharSequence message) {
                        if (authSignal != signal) return;
                        authSignal = null;
                        authenticating = null;
                        render();
                    }
                });
    }
    private void requestSharing(MacClient.Session request, boolean allowControl) {
        if (request == null || request != client.current() || request.sharing || requested != null
                || authenticating != null || !SecurityPolicy.unlocked(this)
                || (allowControl && !RemoteControl.available())) return;
        requested = request;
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
        if (result != RESULT_OK || data == null || !SecurityPolicy.unlocked(this)
                || (session.allowControl && !RemoteControl.available())) { session.finish(2); return; }
        try { ScreenService.start(this, session, result, data); }
        catch (RuntimeException failure) { session.finish(3); }
        render();
    }
}
