package dev.pocketpane.phone;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.hardware.Camera;
import android.os.Bundle;
import android.view.Gravity;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.ReaderException;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.io.IOException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

@SuppressWarnings("deprecation")
public final class ScanActivity extends Activity implements SurfaceHolder.Callback {
    private final ExecutorService decoder = Executors.newSingleThreadExecutor();
    private SurfaceHolder surface;
    private Camera camera;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        SecurityPolicy.protectWindow(getWindow());
        FrameLayout layout = new FrameLayout(this);
        SurfaceView preview = new SurfaceView(this);
        preview.getHolder().addCallback(this);
        layout.addView(preview);
        PaneUi ui = new PaneUi(this);
        View frame = new View(this) {
            final Paint border = new Paint(Paint.ANTI_ALIAS_FLAG);
            @Override protected void onDraw(Canvas canvas) {
                float x = getWidth() / 2f, y = getHeight() / 2f;
                float half = Math.min(x, y) * .69f;
                border.setStyle(Paint.Style.STROKE);
                border.setStrokeWidth(ui.dp(3));
                border.setColor(0xff91ffe0);
                canvas.drawRoundRect(x - half, y - half, x + half, y + half, ui.dp(18), ui.dp(18), border);
            }
        };
        layout.addView(frame);
        TextView hint = new TextView(this);
        hint.setText("Scan the QR code on your Mac");
        hint.setTextSize(18);
        hint.setTextColor(Color.WHITE);
        hint.setBackgroundColor(0xdd101e4a);
        hint.setGravity(Gravity.CENTER);
        layout.addView(hint, new FrameLayout.LayoutParams(-1, -2));
        Button cancel = new Button(this);
        cancel.setText("Cancel scan");
        cancel.setAllCaps(false);
        cancel.setOnClickListener(v -> finish());
        ui.style(cancel, Color.WHITE, 0xff193993);
        FrameLayout.LayoutParams bottom = new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        layout.addView(cancel, bottom);
        getWindow().setDecorFitsSystemWindows(false);
        layout.setOnApplyWindowInsetsListener((view, insets) -> {
            android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            hint.setPadding(ui.dp(20), bars.top + ui.dp(18), ui.dp(20), ui.dp(18));
            bottom.bottomMargin = bars.bottom + ui.dp(18);
            cancel.setLayoutParams(bottom);
            return insets;
        });
        setContentView(layout);
    }
    @Override public void surfaceCreated(SurfaceHolder holder) { surface = holder; open(); }
    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {}
    @Override public void surfaceDestroyed(SurfaceHolder holder) { surface = null; release(); }
    @Override protected void onResume() { super.onResume(); open(); }
    @Override protected void onPause() { release(); super.onPause(); }
    @Override protected void onDestroy() { decoder.shutdownNow(); super.onDestroy(); }

    private void open() {
        if (surface == null || camera != null) return;
        try {
            camera = Camera.open();
            Camera.Parameters params = camera.getParameters();
            if (params.getSupportedFocusModes().contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE))
                params.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
            camera.setParameters(params);
            camera.setDisplayOrientation(90);
            camera.setPreviewDisplay(surface);
            camera.startPreview();
            camera.setOneShotPreviewCallback(this::decode);
        } catch (IOException | RuntimeException failure) {
            Toast.makeText(this, "Could not open the camera.", Toast.LENGTH_LONG).show();
            finish();
        }
    }
    private void release() {
        if (camera != null) { camera.release(); camera = null; }
    }
    private void decode(byte[] data, Camera source) {
        if (source != camera || data == null) return;
        Camera.Size size = source.getParameters().getPreviewSize();
        decoder.execute(() -> {
            try {
                PlanarYUVLuminanceSource image = new PlanarYUVLuminanceSource(data, size.width, size.height,
                    0, 0, size.width, size.height, false);
                String text = new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(image))).getText();
                runOnUiThread(() -> {
                    if (camera != source) return;
                    setResult(RESULT_OK, new Intent().putExtra("qr", text));
                    finish();
                });
            } catch (ReaderException | RuntimeException unreadable) {
                runOnUiThread(() -> { if (source == camera) source.setOneShotPreviewCallback(this::decode); });
            }
        });
    }
}
