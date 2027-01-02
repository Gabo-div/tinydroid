package id.tinydroid.dev;

import android.app.Activity;
import android.app.DownloadManager;
import android.content.Intent;
import android.graphics.Color;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkInfo;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.util.Log;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import java.io.*;
import java.net.*;

/** An app as somebody writes it: a button, a field, and what tests/adb.py asks for (`--es do ...`). What comes of it is in the log. */
public class Main extends Activity {
    static void say(String s) { Log.i("Dev", s); }
    TextView count;
    EditText field;
    int n;
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        Button k = new Button(this);
        k.setText("Press"); k.setOnClickListener(v -> { count.setText("pressed " + ++n); say("pressed " + n); });
        count = new TextView(this); count.setText("pressed 0");
        field = new EditText(this);
        l.addView(k, new LinearLayout.LayoutParams(-1, 300)); l.addView(count); l.addView(field);
        setContentView(l);
        say("open " + getPackageName());
        onNewIntent(getIntent());
    }
    @Override protected void onNewIntent(Intent i) {
        String what = i.getStringExtra("do");
        if (i.getData() != null) say("link " + i.getData());
        if (what != null) new Thread(() -> { try { act(what, i); } catch (Throwable e) { say(what + ": " + e); } }).start();
    }
    private static java.nio.LongBuffer[] kept;
    private static long adds() { long h = 0; for (java.nio.LongBuffer b : kept) for (int j = 0; j < 1 << 17; j++) h = h * 31 + b.get(j); return h; }
    private static byte[] all(InputStream i) throws IOException { ByteArrayOutputStream o = new ByteArrayOutputStream(); byte[] b = new byte[65536]; for (int n; (n = i.read(b)) > 0; ) o.write(b, 0, n); return o.toByteArray(); }
    private static String sum(byte[] b) throws Exception { return String.format("%d %032x", b.length, new java.math.BigInteger(1, java.security.MessageDigest.getInstance("MD5").digest(b))); }
    private void act(String what, Intent i) throws Exception {
        int port = i.getIntExtra("port", 0);
        String host = i.hasExtra("host") ? i.getStringExtra("host") : "127.0.0.1";
        switch (what) {
            // what a bundler or a debugger of Flutter is for: everything that comes in goes back
            case "serve": {
                ServerSocket s = new ServerSocket(port);
                say("serves " + s.getLocalPort());
                echo(() -> { Socket c = s.accept(); return new Closeable[] { c, c.getInputStream(), c.getOutputStream() }; });
                break;
            }
            case "local": {
                android.net.LocalServerSocket s = new android.net.LocalServerSocket(i.getStringExtra("name"));
                say("serves " + i.getStringExtra("name"));
                echo(() -> { android.net.LocalSocket c = s.accept(); return new Closeable[] { c, c.getInputStream(), c.getOutputStream() }; });
                break;
            }
            // a page of a server, as long as it is
            case "get": { HttpURLConnection h = (HttpURLConnection) new URL(i.getStringExtra("url")).openConnection(); h.setConnectTimeout(5000); say("got " + i.getStringExtra("tag") + ' ' + sum(all(h.getInputStream()))); break; }
            // memory that it keeps, and whether all of that is still what it was
            case "keeps": kept = new java.nio.LongBuffer[i.getIntExtra("mb", 1)]; for (int k = 0; k < kept.length; k++) { kept[k] = java.nio.ByteBuffer.allocateDirect(1 << 20).asLongBuffer(); for (int j = 0; j < 1 << 17; j++) kept[k].put(j, k * 31L + j / 3); } say("keeps " + adds()); break;
            case "counts": say("counts " + adds()); break;
            // does it know this package, and could it open it?
            case "sees": { android.content.pm.PackageManager m = getPackageManager(); boolean y; try { m.getPackageInfo(i.getStringExtra("pkg"), 0); y = true; } catch (android.content.pm.PackageManager.NameNotFoundException e) { y = false; } say("sees " + (m.getLaunchIntentForPackage(i.getStringExtra("pkg")) != null) + ' ' + y); break; }
            // a link: does it know who opens it, and off it goes
            case "knows": say("knows " + (new Intent(Intent.ACTION_VIEW, Uri.parse(i.getStringExtra("url"))).resolveActivity(getPackageManager()) != null)); break;
            case "goes": startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(i.getStringExtra("url")))); break;
            // so many bytes there and back
            case "send": {
                byte[] b = new byte[i.getIntExtra("n", 100)];
                new java.util.Random(7).nextBytes(b);
                try (Socket c = new Socket(host, port)) {
                    new Thread(() -> { try { c.getOutputStream().write(b); } catch (IOException e) { say("send: " + e); } }).start();
                    byte[] r = new byte[b.length]; int n = 0;
                    for (int k; n < r.length && (k = c.getInputStream().read(r, n, r.length - n)) > 0; ) n += k;
                    say("back " + i.getStringExtra("tag") + ' ' + (java.util.Arrays.equals(r, b) ? "the same" : "something else, " + n));
                }
                break;
            }
            case "udp": {
                try (DatagramSocket c = new DatagramSocket()) {
                    c.setSoTimeout(2000); c.connect(InetAddress.getByName(host), port);
                    c.send(new DatagramPacket("ping".getBytes(), 4)); DatagramPacket p = new DatagramPacket(new byte[99], 99); c.receive(p);
                    say("udp " + new String(p.getData(), 0, p.getLength()) + " from " + p.getAddress().getHostAddress());
                }
                break;
            }
            // the network as the device tells of it from now on
            case "net": {
                getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
                    @Override public void onAvailable(Network n) { say("net available"); }
                    @Override public void onLost(Network n) { say("net lost"); }
                });
                android.content.IntentFilter f = new android.content.IntentFilter(ConnectivityManager.CONNECTIVITY_ACTION);
                f.addAction(WifiManager.WIFI_STATE_CHANGED_ACTION); f.addAction(WifiManager.NETWORK_STATE_CHANGED_ACTION); f.addAction(Intent.ACTION_AIRPLANE_MODE_CHANGED);
                registerReceiver(new android.content.BroadcastReceiver() { public void onReceive(android.content.Context c, Intent r) {
                    switch (r.getAction()) {
                        case ConnectivityManager.CONNECTIVITY_ACTION: say("net connected " + !r.getBooleanExtra(ConnectivityManager.EXTRA_NO_CONNECTIVITY, false)); break;
                        case WifiManager.WIFI_STATE_CHANGED_ACTION: say("net wifi " + r.getIntExtra(WifiManager.EXTRA_WIFI_STATE, WifiManager.WIFI_STATE_UNKNOWN)); break;
                        case WifiManager.NETWORK_STATE_CHANGED_ACTION: say("net " + ((NetworkInfo) r.getParcelableExtra(WifiManager.EXTRA_NETWORK_INFO)).getState()); break;
                        case Intent.ACTION_AIRPLANE_MODE_CHANGED: say("net airplane " + r.getBooleanExtra("state", false));
                    }
                } }, f);
                break;
            }
            // and what it says to whoever asks
            case "online": {
                ConnectivityManager c = getSystemService(ConnectivityManager.class);
                NetworkInfo n = c.getActiveNetworkInfo();
                say("online " + getSystemService(WifiManager.class).isWifiEnabled() + ' ' + (c.getActiveNetwork() != null) + ' ' + (n != null && n.isConnected()));
                break;
            }
            // a connection that stays until somebody else ends it
            case "holds": try (Socket c = new Socket(host, port)) { say("holds"); say("over " + c.getInputStream().read()); } break;
            // a page that is seen: what it writes to its console, and why it is not there
            case "web": runOnUiThread(() -> {
                WebView w = new WebView(this); setContentView(w); w.getSettings().setJavaScriptEnabled(true);
                w.setWebChromeClient(new WebChromeClient() { @Override public boolean onConsoleMessage(ConsoleMessage m) { say("web " + m.message()); return true; } });
                w.setWebViewClient(new WebViewClient() { @Override public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) { say("web error " + e.getDescription()); } });
                w.loadUrl(i.getStringExtra("url"));
            }); break;
            // what the DownloadManager says of a page, each time it says something else
            case "load": {
                DownloadManager m = getSystemService(DownloadManager.class);
                long id = m.enqueue(new DownloadManager.Request(Uri.parse(i.getStringExtra("url"))));
                for (int was = 0, st = 0; st != DownloadManager.STATUS_SUCCESSFUL && st != DownloadManager.STATUS_FAILED; Thread.sleep(100)) {
                    try (android.database.Cursor c = m.query(new DownloadManager.Query().setFilterById(id))) { c.moveToFirst(); st = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)); }
                    if (st != was) say("load " + (was = st));
                }
                break;
            }
            // the device as an app sees it: dark or light, and what its resources make of that, how large letters are, and how it is held
            case "looks": {
                android.content.res.Configuration c = getResources().getConfiguration();
                android.content.res.TypedArray t = new ContextThemeWrapper(this, android.R.style.Theme_DeviceDefault_DayNight).obtainStyledAttributes(new int[] { android.R.attr.isLightTheme });
                say("looks " + ((c.uiMode & 0x30) == 0x20 ? "dark " : "light ") + (t.getBoolean(0, false) ? "light " : "dark ") + c.fontScale + ' ' + count.getTextSize() + ' ' + (c.orientation == 2 ? "lying" : "upright"));
                break;
            }
            // a page where nothing moves, and that shows a finger as long as it is there
            case "still": runOnUiThread(() -> {
                View v = new View(this); v.setBackgroundColor(Color.WHITE); setContentView(v); say("still");
                v.setOnTouchListener((w, e) -> { w.setBackgroundColor(e.getAction() == MotionEvent.ACTION_DOWN ? Color.BLUE : Color.WHITE); return true; });
            }); break;
            // a window over this one, in the lower part of the screen: it comes from below and goes there again
            case "over": runOnUiThread(() -> {
                android.app.Dialog o = new android.app.Dialog(this); Window w = o.getWindow();
                w.requestFeature(Window.FEATURE_NO_TITLE); o.setContentView(new View(this));
                w.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(Color.RED)); w.setLayout(-1, 600); w.setGravity(Gravity.BOTTOM); w.setDimAmount(.5f);
                w.setWindowAnimations(getResources().getIdentifier("Rises", "style", getPackageName()));
                o.show(); say("over");
            }); break;
            case "ask": runOnUiThread(() -> requestPermissions(new String[] { "android.permission.READ_CONTACTS" }, 1)); break;
            case "bring": {
                android.content.pm.PackageInstaller p = getPackageManager().getPackageInstaller();
                android.content.pm.PackageInstaller.Session s = p.openSession(p.createSession(new android.content.pm.PackageInstaller.SessionParams(1)));
                try (InputStream in = new FileInputStream(i.getStringExtra("file")); OutputStream o = s.openWrite("a", 0, -1)) { byte[] b = new byte[65536]; for (int n; (n = in.read(b)) > 0; ) o.write(b, 0, n); s.fsync(o); }
                registerReceiver(new android.content.BroadcastReceiver() { public void onReceive(android.content.Context c, Intent r) {
                    int st = r.getIntExtra("android.content.pm.extra.STATUS", 9);
                    say("status " + st);
                    if (st == -1) startActivity(r.getParcelableExtra(Intent.EXTRA_INTENT));
                } }, new android.content.IntentFilter("dev.brought"));
                s.commit(android.app.PendingIntent.getBroadcast(this, 1, new Intent("dev.brought"), 0).getIntentSender());
                break;
            }
            // files that are open while others are given up
            case "hold": {
                InputStream[] f = new InputStream[300]; int n = 0;
                for (int k = 0; k < f.length; k++) f[k] = new FileInputStream(getPackageCodePath());
                for (int k = 0; k < 3; k++) { System.gc(); System.runFinalization(); }
                for (InputStream s : f) try { if (s.read() == 'P') n++; s.close(); } catch (IOException e) { }
                say("held " + n);
                break;
            }
            // for two seconds its main thread has the next thing to do before it is through with one
            case "busy": { android.os.Handler h = new android.os.Handler(getMainLooper()); for (int k = 0; k < 80; k++) h.post(() -> android.os.SystemClock.sleep(25)); say("busy " + i.getStringExtra("tag")); break; }
            case "who": say("who " + android.os.Build.MANUFACTURER + '|' + android.os.Build.BRAND + '|' + android.os.Build.MODEL); break;
            case "installer": say("installer " + getPackageManager().getInstallerPackageName(getPackageName())); break;
            default: say(what + "?");
        }
    }
    @Override public void onRequestPermissionsResult(int r, String[] p, int[] g) { say("allowed " + (g.length > 0 && g[0] == 0)); }
    interface Next { Closeable[] come() throws IOException; }
    private static void echo(Next s) throws IOException {
        for (;;) {
            Closeable[] c = s.come();
            new Thread(() -> {
                try { byte[] b = new byte[65536]; for (int n; (n = ((InputStream) c[1]).read(b)) > 0; ) ((OutputStream) c[2]).write(b, 0, n); } catch (IOException e) { }
                try { c[0].close(); } catch (IOException e) { }
                say("over");
            }).start();
        }
    }

    /** It answers whoever has sent it something, also if it goes home at that (`--ez home true`). */
    public static class Hears extends android.content.BroadcastReceiver {
        @Override public void onReceive(android.content.Context c, Intent i) {
            setResultCode(7); setResultData(i.getStringExtra("text"));
            if (i.getBooleanExtra("home", false)) c.startActivity(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }
    /** What nobody may take a picture of, with a dialog above it that anybody may see */
    public static class Secret extends Activity {
        @Override protected void onCreate(Bundle b) {
            super.onCreate(b);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            View v = new View(this); v.setBackgroundColor(Color.MAGENTA); setContentView(v);
            if (getIntent().getBooleanExtra("dialog", false)) {
                View d = new View(this); d.setBackgroundColor(Color.GREEN);
                android.app.Dialog q = new android.app.Dialog(this); q.requestWindowFeature(Window.FEATURE_NO_TITLE); q.setContentView(d, new ViewGroup.LayoutParams(300, 300)); q.show();
            }
        }
        @Override public void onBackPressed() { getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE); }
    }
}
