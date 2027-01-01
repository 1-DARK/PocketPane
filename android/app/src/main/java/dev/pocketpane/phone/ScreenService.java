package dev.pocketpane.phone;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.IntentFilter;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.Image;
import android.media.ImageReader;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.os.IBinder;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.view.WindowManager;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.concurrent.atomic.AtomicLong;

public final class ScreenService extends Service {
    private static final String STOP = "dev.pocketpane.phone.STOP";
    private static final String CHANNEL = "pocketpane_screen";
    private static final int MAX_LONG_EDGE = 960;
    private static final int MAX_FRAME_BYTES = 2 * 1024 * 1024;
    private static final int FRAME_INTERVAL_MS = 125;

    private static final AtomicLong NEXT_REQUEST = new AtomicLong();
    private static PendingShare pending;

    private volatile MacClient.Session session;
    private MediaProjection projection;
    private boolean watchingScreen;
    private final BroadcastReceiver screenOff = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            MacClient.Session active = session;
            if (active != null && Intent.ACTION_SCREEN_OFF.equals(intent.getAction())) active.finish(3);
        }
    };
    private VirtualDisplay display;
    private ImageReader reader;
    private HandlerThread captureThread;
    private Handler captureHandler;
    private volatile long lastFrameTime;
    private int captureWidth;
    private int captureHeight;

    static void start(Context context, MacClient.Session session, int resultCode, Intent data) {
        long id = NEXT_REQUEST.incrementAndGet();
        pending = new PendingShare(id, session, resultCode, data);
        session.sharing = true;
        try {
            context.startForegroundService(new Intent(context, ScreenService.class).putExtra("share", id));
        } catch (RuntimeException failure) {
            pending = null;
            throw failure;
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (intent != null && STOP.equals(intent.getAction())) {
            if (session != null) session.finish(3);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (session != null) return START_NOT_STICKY;

        // Android requires the projection foreground service to start before
        // exchanging the user's approved result for a MediaProjection.
        try {
            startForeground(1, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION);
            PendingShare request = pending;
            pending = null;
            if (intent == null || request == null || intent.getLongExtra("share", -1) != request.id
                    || request.session != MacClient.INSTANCE.current()) {
                stopSelf();
                return START_NOT_STICKY;
            }
            session = request.session;
            session.onClosed = this::stopSelf;
            // Never resume a view-only or control session after the screen locks.
            registerReceiver(screenOff, new IntentFilter(Intent.ACTION_SCREEN_OFF));
            watchingScreen = true;
            if (!SecurityPolicy.unlocked(this)) {
                session.finish(3);
                return START_NOT_STICKY;
            }

            MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
            projection = manager.getMediaProjection(request.resultCode, request.data);
            if (projection == null) {
                stopSelf();
                return START_NOT_STICKY;
            }

            captureThread = new HandlerThread("PocketPane screen capture");
            captureThread.start();
            captureHandler = new Handler(captureThread.getLooper());
            projection.registerCallback(new MediaProjection.Callback() {
                @Override
                public void onStop() {
                    if (session != null) session.finish(3);
                    stopSelf();
                }

                @Override
                public void onCapturedContentResize(int width, int height) {
                    if (display != null) resizeCapture(width, height);
                }
            }, MacClient.INSTANCE.main);

            Rect bounds = getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
            resizeCapture(bounds.width(), bounds.height());
            captureHandler.postDelayed(heartbeat, 3000);
            if (session.allowControl) {
                RemoteSession controls = new RemoteSession(this, session);
                session.remote = controls;
                if (!controls.live()) { stopSelf(); return START_NOT_STICKY; }
                RemoteControl.attach(controls);
                new Thread(controls::catalog, "PocketPane launcher").start();
            }
        } catch (RuntimeException failure) {
            PendingShare request = pending;
            pending = null;
            if (request != null) request.session.finish(3);
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        if (android.os.Build.VERSION.SDK_INT < 34 && display != null) {
            Rect bounds = getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
            resizeCapture(bounds.width(), bounds.height());
        }
    }

    private void resizeCapture(int width, int height) {
        if (width <= 0 || height <= 0) return;
        float scale = Math.min(1f, (float) MAX_LONG_EDGE / Math.max(width, height));
        int scaledWidth = Math.max(1, Math.round(width * scale));
        int scaledHeight = Math.max(1, Math.round(height * scale));
        if (scaledWidth == captureWidth && scaledHeight == captureHeight) return;
        captureWidth = scaledWidth;
        captureHeight = scaledHeight;

        int density = getResources().getConfiguration().densityDpi;
        ImageReader previous = reader;
        reader = ImageReader.newInstance(scaledWidth, scaledHeight, PixelFormat.RGBA_8888, 2);
        reader.setOnImageAvailableListener(this::sendFrame, captureHandler);

        if (display == null) {
            display = projection.createVirtualDisplay("PocketPane", scaledWidth, scaledHeight,
                density, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, reader.getSurface(), null, null);
        } else {
            display.resize(scaledWidth, scaledHeight, density);
            display.setSurface(reader.getSurface());
        }
        if (previous != null) captureHandler.post(previous::close);
    }

    private void sendFrame(ImageReader source) {
        MacClient.Session active = session;
        if (active == null) return;
        if (!SecurityPolicy.unlocked(this)) { active.finish(3); return; }
        byte[] frame;
        try (Image image = source.acquireLatestImage()) {
            long now = SystemClock.elapsedRealtime();
            if (image == null || now - lastFrameTime < FRAME_INTERVAL_MS) return;
            int width = image.getWidth();
            int height = image.getHeight();
            Image.Plane plane = image.getPlanes()[0];
            Bitmap content = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            try {
                content.copyPixelsFromBuffer(pixels(plane, width, height));
                ByteArrayOutputStream compressed = new ByteArrayOutputStream();
                if (!content.compress(Bitmap.CompressFormat.JPEG, 72, compressed)) return;
                frame = compressed.toByteArray();
            } finally {
                content.recycle();
            }
            lastFrameTime = now;
        } catch (IllegalStateException closed) {
            // Rotation may close the prior reader while a callback is queued.
            return;
        } catch (RuntimeException failure) {
            stopSelf();
            return;
        }

        if (frame.length <= MAX_FRAME_BYTES) {
            try {
                active.frame(frame);
            } catch (IOException disconnected) {
                active.finish(0);
                stopSelf();
            }
        }
    }

    private ByteBuffer pixels(Image.Plane plane, int width, int height) {
        ByteBuffer source = plane.getBuffer();
        int rowBytes = width * 4;
        if (plane.getRowStride() == rowBytes) return source;

        ByteBuffer packed = ByteBuffer.allocate(rowBytes * height);
        ByteBuffer row = source.duplicate();
        for (int index = 0; index < height; index++) {
            int start = index * plane.getRowStride();
            row.limit(start + rowBytes).position(start);
            packed.put(row);
        }
        packed.flip();
        return packed;
    }

    private final Runnable heartbeat = new Runnable() {
        @Override
        public void run() {
            MacClient.Session active = session;
            if (active == null) return;
            if (!SecurityPolicy.unlocked(ScreenService.this)) { active.finish(3); return; }
            try {
                if (SystemClock.elapsedRealtime() - lastFrameTime >= 3000) active.heartbeat();
            } catch (IOException disconnected) {
                active.finish(0);
                stopSelf();
                return;
            }
            if (captureHandler != null) captureHandler.postDelayed(this, 3000);
        }
    };

    private Notification notification() {
        NotificationManager manager = getSystemService(NotificationManager.class);
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,
            "PocketPane screen sharing", NotificationManager.IMPORTANCE_LOW));
        PendingIntent stop = PendingIntent.getService(this, 0,
            new Intent(this, ScreenService.class).setAction(STOP), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_menu_view)
            .setContentTitle(pending != null && pending.session.allowControl
                ? "PocketPane: screen sharing and Mac control active" : "PocketPane is sharing your screen")
            .setOngoing(true)
            .addAction(new Notification.Action.Builder(null, "Stop sharing", stop).build())
            .build();
    }

    @Override
    public void onDestroy() {
        MacClient.Session active = session;
        session = null;
        if (watchingScreen) unregisterReceiver(screenOff);
        if (active != null) {
            active.onClosed = null;
            active.finish(3);
        }
        if (display != null) display.release();
        if (projection != null) projection.stop();
        if (captureHandler != null) captureHandler.removeCallbacks(heartbeat);
        if (reader != null && captureHandler != null) captureHandler.post(reader::close);
        if (captureThread != null) captureThread.quitSafely();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private static final class PendingShare {
        final long id;
        final MacClient.Session session;
        final int resultCode;
        final Intent data;

        PendingShare(long id, MacClient.Session session, int resultCode, Intent data) {
            this.id = id;
            this.session = session;
            this.resultCode = resultCode;
            this.data = data;
        }
    }
}
