package com.renstek.ninedarter;

import android.os.Build;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.KeyStore;
import java.security.cert.CertificateException;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import javax.net.ssl.HttpsURLConnection;
import javax.net.ssl.SSLContext;
import javax.net.ssl.TrustManager;
import javax.net.ssl.TrustManagerFactory;
import javax.net.ssl.X509TrustManager;

/** Connections to GitHub on Android 5 to 7.0: those phones do not know the root certificates GitHub uses today (res/raw/roots.txt). */
class Roots {
  static boolean needed() { return Build.VERSION.SDK_INT < 25; }

  static HttpURLConnection open(String url, InputStream pem) throws Exception {
    HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
    if (pem != null && c instanceof HttpsURLConnection) {
      SSLContext s = SSLContext.getInstance("TLS"); s.init(null, new TrustManager[] { both(manager(null), manager(own(pem))) }, null);
      ((HttpsURLConnection) c).setSSLSocketFactory(s.getSocketFactory());
    }
    c.setConnectTimeout(15000); c.setReadTimeout(30000);
    return c;
  }

  private static KeyStore own(InputStream pem) throws Exception {
    ByteArrayOutputStream b = new ByteArrayOutputStream(); Files.copy(pem, b); pem.close();
    KeyStore k = KeyStore.getInstance(KeyStore.getDefaultType()); k.load(null, null); int n = 0;
    for (String one : b.toString("US-ASCII").split("(?<=-----END CERTIFICATE-----)\\s*")) if (one.contains("BEGIN"))
      k.setCertificateEntry("r" + n++, CertificateFactory.getInstance("X.509").generateCertificate(new ByteArrayInputStream(one.getBytes("US-ASCII"))));
    return k;
  }

  private static X509TrustManager manager(KeyStore k) throws Exception {
    TrustManagerFactory f = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm()); f.init(k);
    for (TrustManager t : f.getTrustManagers()) if (t instanceof X509TrustManager) return (X509TrustManager) t;
    throw new Exception("no trust manager");
  }

  /** The phone's own certificates first, then ours: one of them has to accept the whole chain. */
  private static X509TrustManager both(X509TrustManager phone, X509TrustManager ours) {
    return new X509TrustManager() {
      @Override public void checkClientTrusted(X509Certificate[] c, String t) throws CertificateException { phone.checkClientTrusted(c, t); }
      @Override public void checkServerTrusted(X509Certificate[] c, String t) throws CertificateException { try { phone.checkServerTrusted(c, t); } catch (CertificateException e) { ours.checkServerTrusted(c, t); } }
      @Override public X509Certificate[] getAcceptedIssuers() { return phone.getAcceptedIssuers(); }
    };
  }
}
