package dev.pocketpane.phone;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.os.Handler;
import android.os.Looper;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.Socket;
import java.util.LinkedHashSet;
import java.util.Set;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.net.ssl.SSLSocket;

// One selected Mac at a time. Discovery supplies addresses, never identity.
final class MacClient {
    static final MacClient INSTANCE = new MacClient();
    final Handler main = new Handler(Looper.getMainLooper());
    private final java.util.concurrent.ExecutorService worker = Executors.newSingleThreadExecutor();
    private SharedPreferences saved;
    private NsdManager nsd;
    private NsdManager.DiscoveryListener discovery;
    private final java.util.Map<String,String> addresses = new java.util.concurrent.ConcurrentHashMap<>();
    private volatile Runnable observer;
    private volatile Link selected;
    private volatile Session current;
    private String error;

    void start(Context context, Runnable callback) {
        saved = context.getSharedPreferences("paired-macs", Context.MODE_PRIVATE);
        nsd = context.getSystemService(NsdManager.class);
        observer = callback;
        if (selected == null && !devices().isEmpty()) select(saved.getString("last", devices().iterator().next()), null);
        discover();
        notifyObserver();
    }

    synchronized void stop() {
        observer = null;
        if (discovery != null) {
            try { nsd.stopServiceDiscovery(discovery); } catch (RuntimeException ignored) {}
            discovery = null;
        }
        if (current == null && selected != null) cancel();
        addresses.clear();
    }

    Session current() { return current; }
    Set<String> devices() {
        Set<String> result = new LinkedHashSet<>(saved.getAll().keySet());
        result.remove("last");
        return result;
    }
    String selectedPin() { return selected == null ? "" : selected.pin; }
    boolean pairing() { return selected != null && selected.pairing; }
    boolean needsCode() { return selected != null && selected.waiting; }
    String status() {
        if (error != null) return error;
        if (selected == null) return "On your Mac, choose Pair new device. Then scan its QR code here.";
        return selected.status;
    }
    void submit(String code) {
        if (needsCode() && code.matches("[0-9]{6}")) selected.codes.offer(code);
    }
    void pair(String qr) {
        try {
            Pairing invitation = new Pairing(qr);
            select(invitation.pin, invitation);
        } catch (IllegalArgumentException invalid) {
            error = "Not a PocketPane pairing code. Scan the QR on your Mac.";
            notifyObserver();
        }
    }
    synchronized void cancel() {
        Link old = selected;
        selected = null;
        error = null;
        if (old != null) {
            old.codes.offer("");
            closeAsync(old.socket);
        }
        notifyObserver();
    }
    synchronized void select(String pin, Pairing invitation) {
        if (current != null) return;
        cancel();
        Link next = new Link(pin, invitation);
        selected = next;
        worker.execute(next);
        notifyObserver();
    }
    synchronized void forget(String pin) {
        if (pin.equals(selectedPin())) cancel();
        SharedPreferences.Editor edit = saved.edit().remove(pin);
        if (pin.equals(saved.getString("last", ""))) edit.remove("last");
        edit.apply();
        new Thread(() -> {
            try { Pairing.forget(pin); }
            catch (Exception e) { main.post(() -> { error = "Could not remove the Keystore key."; notifyObserver(); }); }
        }, "Forget Mac").start();
        notifyObserver();
    }

    private void notifyObserver() {
        main.post(() -> { if (observer != null) observer.run(); });
    }

    private void discover() {
        if (discovery != null || nsd == null) return;
        discovery = new NsdManager.DiscoveryListener() {
            public void onDiscoveryStarted(String type) {}
            public void onDiscoveryStopped(String type) {}
            public void onStartDiscoveryFailed(String type, int code) {}
            public void onStopDiscoveryFailed(String type, int code) {}
            public void onServiceLost(NsdServiceInfo service) {}
            public void onServiceFound(NsdServiceInfo service) {
                String name = service.getServiceName();
                if (!name.startsWith("PocketPane-")) return;
                String prefix = name.substring("PocketPane-".length());
                if (prefix.length() != 16 || devices().stream().noneMatch(pin -> pin.startsWith(prefix))) return;
                try {
                    nsd.resolveService(service, new NsdManager.ResolveListener() {
                        public void onResolveFailed(NsdServiceInfo info, int code) {}
                        public void onServiceResolved(NsdServiceInfo info) {
                            if (info.getPort() != Pairing.PORT || info.getHost() == null) return;
                            String ip = info.getHost().getHostAddress();
                            if (Pairing.local(ip)) addresses.put(prefix, ip);
                        }
                    });
                } catch (RuntimeException ignored) { /* Cached IP still works without Bonjour. */ }
            }
        };
        try { nsd.discoverServices("_pocketpane._tcp.", NsdManager.PROTOCOL_DNS_SD, discovery); }
        catch (RuntimeException ignored) { discovery = null; }
    }

    private final class Link implements Runnable {
        final String pin;
        final Pairing invitation;
        final ArrayBlockingQueue<String> codes = new ArrayBlockingQueue<>(1);
        volatile SSLSocket socket;
        volatile boolean pairing;
        volatile boolean waiting;
        volatile String status = "Looking for your Mac…";

        Link(String pin, Pairing invitation) {
            this.pin = pin;
            this.invitation = invitation;
            pairing = invitation != null;
        }
        void status(String text) { status = text; notifyObserver(); }

        @Override public void run() {
            try { reconnect(); }
            finally {
                // Projection can outlive the activity. Reconnect if the UI returned
                // just as the previous worker was shutting down.
                main.post(() -> {
                    if (selected != this || current != null) return;
                    selected = null;
                    if (observer != null && saved.contains(pin)) select(pin, null);
                });
            }
        }

        private void reconnect() {
            while (selected == this && observer != null) {
                Set<String> candidates = new LinkedHashSet<>();
                if (pairing) java.util.Collections.addAll(candidates, invitation.addresses);
                else {
                    String discovered = addresses.get(pin.substring(0,16));
                    if (discovered != null) candidates.add(discovered);
                    candidates.add(saved.getString(pin, ""));
                }
                for (String ip : candidates) {
                    if (selected != this || observer == null) return;
                    try { socket = Pairing.connect(pin, ip); }
                    catch (Exception offline) { continue; }
                    try (SSLSocket connection = socket) {
                        if (selected != this) return;
                        exchange(connection, ip);
                    } catch (Exception lost) {
                        if (pairing) { fail("Pairing failed or expired. Generate a new QR code and try again."); return; }
                    } finally { socket = null; }
                    break;
                }
                if (pairing) { fail("Could not reach the Mac. Check Wi-Fi or hotspot and scan again."); return; }
                if (selected != this) return;
                status("Mac offline. Reconnecting over Wi-Fi or hotspot…");
                try { Thread.sleep(2000); } catch (InterruptedException done) { return; }
            }
        }

        void fail(String reason) {
            main.post(() -> {
                if (selected != this) return;
                cancel();
                error = reason;
                notifyObserver();
            });
        }

        void exchange(SSLSocket connection, String ip) throws Exception {
            DataInputStream input = new DataInputStream(connection.getInputStream());
            DataOutputStream output = new DataOutputStream(new BufferedOutputStream(connection.getOutputStream()));
            Pairing.authenticate(pin, pairing ? invitation.token : null, input, output);
            int reply = input.readUnsignedByte();
            long deadline = android.os.SystemClock.elapsedRealtime() + 60000;
            int attempts = 0;
            while (pairing && reply == 1 && attempts < 3) {
                waiting = true;
                status(attempts++ == 0 ? "Enter the 6-digit code shown on your Mac." : "Incorrect code. Try again.");
                String code = codes.poll(deadline - android.os.SystemClock.elapsedRealtime(), TimeUnit.MILLISECONDS);
                waiting = false;
                if (selected != this || code == null || code.isEmpty()) throw new IOException();
                output.writeBytes(code);
                output.flush();
                reply = input.readUnsignedByte();
            }
            if (reply == 4 && !pairing) throw new IOException("Previous connection is still closing");
            // A new Mac must not be saved if it skips the user's OTP step.
            if (!SecurityPolicy.acceptReply(pairing, attempts, reply)) {
                fail("Mac declined this connection. Pair again using a new QR code.");
                return;
            }
            synchronized (MacClient.this) {
                if (selected != this) return;
                saved.edit().putString(pin, ip).putString("last", pin).apply();
                pairing = false;
            }
            status("Connected to Mac · " + pin.substring(0,8) + ". Select Start mirroring on the Mac.");
            connection.setSoTimeout(12000);
            while (selected == this && observer != null) {
                int command = input.readUnsignedByte();
                if (command == 0) { output.writeByte(0); output.flush(); continue; }
                if (command != 1) throw new IOException();
                Session request = new Session(connection, output, pin);
                synchronized (MacClient.this) {
                    if (selected != this || observer == null || current != null) return;
                    current = request;
                }
                notifyObserver();
                main.postDelayed(() -> { if (current == request && !request.sharing) request.finish(2); }, 90000);
                try {
                    connection.setSoTimeout(0);
                    // EOF still ends capture. A view-only session accepts no input.
                    while (current == request) {
                        int size = input.readInt();
                        RemoteSession remote = request.remote;
                        if (remote == null || size < 1 || size > 4096) throw new IOException();
                        byte[] bytes = new byte[size];
                        input.readFully(bytes);
                        remote.receive(bytes);
                    }
                } finally { request.finish(0); }
                return;
            }
        }
    }

    private static void closeAsync(Socket socket) {
        if (socket != null) new Thread(() -> { try { socket.close(); } catch (IOException ignored) {} }, "Close Mac").start();
    }

    final class Session {
        private final SSLSocket socket;
        private final DataOutputStream output;
        private final AtomicBoolean closed = new AtomicBoolean();
        final String pin;
        volatile boolean sharing;
        volatile boolean allowControl;
        volatile RemoteSession remote;
        volatile Runnable onClosed;
        Session(SSLSocket socket, DataOutputStream output, String pin) {
            this.socket = socket;
            this.output = output;
            this.pin = pin;
        }
        synchronized void metadata(int kind, byte[] data) throws IOException {
            if (closed.get() || !sharing || !allowControl || remote == null) return;
            output.writeByte(kind);
            output.writeInt(data.length);
            output.write(data);
            output.flush();
        }
        synchronized void frame(byte[] jpeg) throws IOException {
            if (closed.get() || !sharing) return;
            output.writeByte(1);
            output.writeInt(jpeg.length);
            output.write(jpeg);
            output.flush();
        }
        synchronized void heartbeat() throws IOException {
            if (closed.get() || !sharing) return;
            output.writeByte(4);
            output.flush();
        }
        void finish(int status) {
            if (!closed.compareAndSet(false, true)) return;
            RemoteSession controls = remote;
            remote = null;
            if (controls != null) main.post(() -> RemoteControl.detach(controls));
            if (status != 0) {
                new Thread(() -> {
                    try {
                        synchronized (this) { output.writeByte(status); output.flush(); }
                    } catch (IOException ignored) {}
                    finally { closeAsync(socket); }
                }, "End sharing").start();
                main.postDelayed(() -> closeAsync(socket), 1000);
            } else closeAsync(socket);
            synchronized (MacClient.this) { if (current == this) current = null; }
            if (onClosed != null) main.post(onClosed);
            notifyObserver();
        }
    }
}
