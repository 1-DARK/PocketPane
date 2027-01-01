package dev.pocketpane.phone;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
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
        TextView hint = new TextView(this);
        hint.setText("Scan the QR code on your Mac");
        hint.setTextSize(18);
        hint.setTextColor(Color.WHITE);
        hint.setBackgroundColor(0xb0000000);
        hint.setGravity(Gravity.CENTER);
        hint.setPadding(20, 125, 20, 40);
        layout.addView(hint, new FrameLayout.LayoutParams(-1, -2));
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
