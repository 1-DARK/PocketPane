package dev.pocketpane.phone;

import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.math.BigInteger;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.KeyPairGenerator;
import java.security.KeyStore;
import java.security.MessageDigest;
import java.security.PrivateKey;
import java.security.Signature;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.security.interfaces.ECPublicKey;
import java.security.spec.ECGenParameterSpec;
import java.util.Locale;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;

final class Pairing {
    static final int PORT = 47851;
    final String pin;
    final String[] addresses;
    final byte[] token;

    Pairing(String qr) {
        if (qr == null || qr.length() > 300) throw new IllegalArgumentException();
        String[] fields = qr.split("\\|", -1);
        if (fields.length != 4 || !fields[0].equals("PP3") || !fields[1].matches("[0-9a-f]{64}")
                || !fields[2].matches("[0-9a-f]{32}")) throw new IllegalArgumentException();
        pin = fields[1];
        token = fields[2].getBytes(StandardCharsets.US_ASCII);
        addresses = fields[3].split(",", -1);
        if (addresses.length > 12) throw new IllegalArgumentException();
        for (String address : addresses) if (!local(address)) throw new IllegalArgumentException();
    }

    static boolean local(String ip) {
        if (ip == null || !ip.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}")) return false;
        for (String octet : ip.split("\\.")) if (Integer.parseInt(octet) > 255) return false;
        try {
            InetAddress addr = InetAddress.getByName(ip);
            return addr instanceof Inet4Address && addr.isSiteLocalAddress() && ip.equals(addr.getHostAddress());
        } catch (IOException e) { return false; }
    }

    static SSLSocket connect(String pin, String address) throws Exception {
        if (!local(address)) throw new IOException();
        SSLContext context = SSLContext.getInstance("TLS");
        context.init(null, new TrustManager[]{new X509TrustManager() {
            public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
            public void checkClientTrusted(X509Certificate[] chain, String type) throws CertificateException {
                throw new CertificateException();
            }
            public void checkServerTrusted(X509Certificate[] chain, String type) throws CertificateException {
                if (chain == null || chain.length == 0) throw new CertificateException();
                chain[0].checkValidity();
                try {
                    byte[] digest = MessageDigest.getInstance("SHA-256").digest(chain[0].getEncoded());
                    if (!pin.equals(String.format(Locale.ROOT, "%064x", new BigInteger(1, digest))))
                        throw new CertificateException("Mac identity mismatch");
                } catch (java.security.NoSuchAlgorithmException e) { throw new CertificateException(e); }
            }
        }}, null);
        Socket tcp = new Socket();
        try {
            tcp.connect(new InetSocketAddress(address, PORT), 1800);
            SSLSocket socket = (SSLSocket) context.getSocketFactory().createSocket(tcp, address, PORT, true);
            socket.setEnabledProtocols(new String[]{"TLSv1.3"});
            socket.setSoTimeout(5000);
            socket.startHandshake();
            return socket;
        } catch (Exception e) { tcp.close(); throw e; }
    }

    static void authenticate(String pin, byte[] token, DataInputStream in, DataOutputStream out) throws Exception {
        String alias = "pocketpane-" + pin;
        KeyStore store = keyStore();
        if (!store.containsAlias(alias)) {
            if (token == null) throw new IOException("Missing identity");
            KeyPairGenerator generator = KeyPairGenerator.getInstance("EC", "AndroidKeyStore");
            generator.initialize(new KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(new ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256).build());
            generator.generateKeyPair();
        }
        ECPublicKey key = (ECPublicKey) store.getCertificate(alias).getPublicKey();
        byte[] model = Build.MODEL.getBytes(StandardCharsets.UTF_8);
        out.writeBytes("PPC3");
        out.write(token == null ? new byte[32] : token);
        out.writeByte(4);
        out.write(coordinate(key.getW().getAffineX()));
        out.write(coordinate(key.getW().getAffineY()));
        out.writeByte(Math.min(128, model.length));
        out.write(model, 0, Math.min(128, model.length));
        out.flush();
        byte[] challenge = new byte[32];
        in.readFully(challenge);
        Signature signer = Signature.getInstance("SHA256withECDSA");
        signer.initSign((PrivateKey) store.getKey(alias, null));
        signer.update(challenge);
        byte[] proof = signer.sign();
        out.writeByte(proof.length);
        out.write(proof);
        out.flush();
    }

    private static byte[] coordinate(BigInteger n) {
        byte[] raw = n.toByteArray();
        byte[] result = new byte[32];
        int length = Math.min(32, raw.length);
        System.arraycopy(raw, raw.length - length, result, 32 - length, length);
        return result;
    }

    private static KeyStore keyStore() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        return store;
    }

    static void forget(String pin) throws Exception { keyStore().deleteEntry("pocketpane-" + pin); }
}
