package dev.pocketpane.phone;

import android.os.Handler;
import android.os.Looper;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.net.Socket;
import java.security.KeyPairGenerator;
import java.security.KeyStore;
import java.security.spec.ECGenParameterSpec;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;

import javax.net.ssl.KeyManagerFactory;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLServerSocket;
import javax.net.ssl.SSLSocket;

final class HotspotServer {
    static final HotspotServer INSTANCE = new HotspotServer();
    private static final int PORT = 47851;
    private static final String KEY_ALIAS = "pocketpane-hotspot";
    private static final int APPROVAL_TIMEOUT_MS = 90_000;
    private static final byte[] CLIENT_HELLO = {'P', 'P', 'C', '1'};
    private static final byte[] SERVER_HELLO = {'P', 'P', 'S', '1'};

    final Handler main = new Handler(Looper.getMainLooper());
    private volatile Session current;
    private volatile boolean listening;
    private volatile boolean acceptRequests;
    private volatile String error;
    private Runnable observer;

    void setObserver(Runnable observer) {
        this.observer = observer;
        this.acceptRequests = observer != null;
        notifyObserver();
    }

    synchronized void start() {
        if (listening) return;
        listening = true;
        error = null;
        new Thread(this::listen, "PocketPane hotspot listener").start();
    }

    Session current() {
        return current;
    }

    String error() {
        return error;
    }

    static List<String> localAddresses() {
        List<String> addresses = new ArrayList<>();
        try {
            for (NetworkInterface network : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!network.isUp() || network.isLoopback()) continue;
                for (InetAddress address : Collections.list(network.getInetAddresses())) {
                    if (address instanceof Inet4Address && address.isSiteLocalAddress()) {
                        addresses.add(address.getHostAddress());
                    }
                }
            }
        } catch (IOException ignored) {
            // Automatic discovery on the Mac remains available.
        }
        return addresses;
    }

    private void listen() {
        try (SSLServerSocket server = (SSLServerSocket) tlsContext().getServerSocketFactory().createServerSocket(PORT)) {
            notifyObserver();
            while (true) {
                SSLSocket socket = (SSLSocket) server.accept();
                if (!acceptRequests || current != null
                        || !socket.getInetAddress().isSiteLocalAddress()
                        || !socket.getLocalAddress().isSiteLocalAddress()) {
                    close(socket);
                    continue;
                }
                receiveRequest(socket);
            }
        } catch (Exception failure) {
            error = "Could not listen for hotspot connections. Reopen PocketPane to retry.";
            listening = false;
            notifyObserver();
        }
    }

    private void receiveRequest(SSLSocket socket) {
        try {
            socket.setSoTimeout(4_000);
            DataInputStream input = new DataInputStream(socket.getInputStream());
            byte[] hello = new byte[CLIENT_HELLO.length];
            input.readFully(hello);
            if (!Arrays.equals(hello, CLIENT_HELLO) || !acceptRequests) {
                close(socket);
                return;
            }

            socket.setSoTimeout(0);
            Session session = new Session(socket);
            synchronized (this) {
                current = session;
            }
            session.output.write(SERVER_HELLO);
            session.output.flush();
            notifyObserver();
            main.postDelayed(() -> {
                if (current == session && !session.sharing) session.finish(2);
            }, APPROVAL_TIMEOUT_MS);

            new Thread(() -> {
                try {
                    input.read();
                } catch (IOException ignored) {
                    // A disconnected Mac and a closed stream have the same cleanup.
                } finally {
                    session.finish(0);
                }
            }, "PocketPane connection monitor").start();
        } catch (IOException failure) {
            Session session = current;
            if (session != null && session.socket == socket) session.finish(0);
            else close(socket);
        }
    }

    private void notifyObserver() {
        main.post(() -> {
            if (observer != null) observer.run();
        });
    }

    private static SSLContext tlsContext() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (!store.containsAlias(KEY_ALIAS)) {
            KeyPairGenerator generator = KeyPairGenerator.getInstance("EC", "AndroidKeyStore");
            generator.initialize(new KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(new ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA384, KeyProperties.DIGEST_SHA512)
                .build());
            generator.generateKeyPair();
        }
        KeyManagerFactory managers = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
        managers.init(store, null);
        SSLContext context = SSLContext.getInstance("TLS");
        context.init(managers.getKeyManagers(), null, null);
        return context;
    }

    private static void close(Socket socket) {
        try {
            socket.close();
        } catch (IOException ignored) {
            // Closing an already disconnected socket needs no recovery.
        }
    }

    final class Session {
        private final SSLSocket socket;
        private final DataOutputStream output;
        private final AtomicBoolean closed = new AtomicBoolean();
        final String address;
        volatile boolean sharing;
        volatile Runnable onClosed;

        Session(SSLSocket socket) throws IOException {
            this.socket = socket;
            this.address = socket.getInetAddress().getHostAddress();
            this.output = new DataOutputStream(new BufferedOutputStream(socket.getOutputStream()));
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
            if (status != 0) {
                // Write the terminal status off the UI thread. Closing the socket
                // from the timeout also unblocks any stalled screen frame write.
                new Thread(() -> {
                    try {
                        synchronized (this) {
                            output.writeByte(status);
                            output.flush();
                        }
                    } catch (IOException ignored) {
                        // The peer may already have disconnected.
                    } finally {
                        close(socket);
                    }
                }, "PocketPane close notification").start();
                main.postDelayed(() -> close(socket), 1000);
            } else {
                close(socket);
            }
            synchronized (HotspotServer.this) {
                if (current == this) current = null;
            }
            Runnable callback = onClosed;
            if (callback != null) main.post(callback);
            notifyObserver();
        }
    }
}
