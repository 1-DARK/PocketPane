package dev.pocketpane.phone;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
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
    private Button approve, decline, scan, verify, cancel;
    private MacClient.Session requested;
    private String scannedQr;

    @Override public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        ScrollView scroll = new ScrollView(this);
        layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(dp(24), dp(54), dp(24), dp(36));
        layout.setBackgroundColor(Color.rgb(247,244,252));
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
        approve = button(layout, "Share screen", v -> requestSharing());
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
        setContentView(scroll);
    }
    private TextView label(String text, int size) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(Color.rgb(33,24,45));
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
        if (scannedQr != null) {
            client.pair(scannedQr);
            scannedQr = null;
        }
    }
    @Override protected void onStop() { client.stop(); super.onStop(); }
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
        scan.setVisibility(idle ? View.VISIBLE : View.GONE);
        code.setVisibility(client.needsCode() ? View.VISIBLE : View.GONE);
        verify.setVisibility(code.getVisibility());
        if (!client.needsCode()) code.setText("");
        cancel.setVisibility(client.pairing() ? View.VISIBLE : View.GONE);
        approve.setVisibility(pending ? View.VISIBLE : View.GONE);
        approve.setEnabled(requested == null);
        decline.setVisibility(session == null ? View.GONE : View.VISIBLE);
        decline.setText(pending ? "Decline" : "Stop sharing");
        status.setText(session == null ? client.status() : pending
            ? "Mac · " + session.pin.substring(0,8) + " wants to view your screen. Only approve a request you started."
            : "Sharing with Mac · " + session.pin.substring(0,8));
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
    private void requestSharing() {
        requested = client.current();
        if (requested == null || requested.sharing) { requested = null; return; }
        MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
        startActivityForResult(manager.createScreenCaptureIntent(), SHARE);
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
