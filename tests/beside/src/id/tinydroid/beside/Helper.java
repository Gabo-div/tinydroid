package id.tinydroid.beside;

import android.app.*;
import android.graphics.Bitmap;
import android.net.*;
import android.os.*;
import android.os.Process;
import android.system.*;
import android.view.*;
import android.view.accessibility.*;
import java.io.*;

/**
 * What tools for tests bring along: a package with nothing to show, started with `am instrument`, that looks at the app in front. It says what it sees (or answers `-e ask QUESTION`) and ends, or,
 * with `-e socket NAME`, answers one question for each connection, with calls that never wait for longer than they are told. `-e port N`: the same for whoever connects to this port.
 */
public final class Helper extends Instrumentation {
    private Bundle args;
    @Override public void onCreate(Bundle a) { super.onCreate(a); args = a; start(); }
    @Override public void onStart() {
        super.onStart();
        Bundle b = new Bundle();
        String name = args.getString("socket"), port = args.getString("port");
        if (port != null) { serve(Integer.parseInt(port)); return; }
        if (name == null) { b.putString("saw", ask(args.getString("ask", "tree"), null)); finish(7, b); return; }
        try (LocalServerSocket s = new LocalServerSocket(name)) {
            b.putString("ready", name); b.putString("secret", args.getString("secret"));
            sendStatus(2, b);
            for (String q = ""; !q.equals("quit"); ) try (LocalSocket c = s.accept()) { q = line(c.getFileDescriptor()); say(c.getFileDescriptor(), ask(q, c)); }
        } catch (IOException | ErrnoException e) { b = new Bundle(); b.putString("fell", e.toString()); finish(1, b); return; }
        b = new Bundle(); b.putString("said", "goodbye"); finish(3, b);
    }
    private void serve(int port) {
        Bundle b = new Bundle();
        try (java.net.ServerSocket s = new java.net.ServerSocket(port)) {
            for (String q = ""; !"quit".equals(q); ) try (java.net.Socket c = s.accept()) {
                q = new BufferedReader(new InputStreamReader(c.getInputStream())).readLine();
                if (q == null) continue;
                // `hear Q`: it says that it has heard, and has some work with the answer when that is done. So does every server that speaks HTTP/2
                boolean hears = q.startsWith("hear ");
                if (hears) c.getOutputStream().write("heard, ".getBytes());
                String a = ask(hears ? q.substring(5) : q, null);
                for (long t = SystemClock.uptimeMillis() + 150; hears && SystemClock.uptimeMillis() < t; ) { }
                c.getOutputStream().write(a.getBytes());
            }
        } catch (IOException e) { b.putString("fell", e.toString()); }
        finish(4, b);
    }
    private static final int DONTWAIT = 0x40, NOSIGNAL = 0x4000;
    private static void await(FileDescriptor f, int what) throws ErrnoException { StructPollfd p = new StructPollfd(); p.fd = f; p.events = (short) what; if (Os.poll(new StructPollfd[] { p }, 5000) != 1) throw new ErrnoException("poll", OsConstants.ETIMEDOUT); }
    private static String line(FileDescriptor f) throws ErrnoException, IOException {
        byte[] b = new byte[1000];
        for (int n = 0; ; ) {
            try { int k = Os.recvfrom(f, b, n, b.length - n, DONTWAIT, null); if (k == 0) return ""; n += k; } catch (ErrnoException e) { if (e.errno != OsConstants.EAGAIN) throw e; await(f, OsConstants.POLLIN); }
            if (n > 0 && b[n - 1] == '\n') return new String(b, 0, n - 1);
        }
    }
    private static void say(FileDescriptor f, String s) throws ErrnoException, IOException {
        byte[] b = s.getBytes();
        for (int n = 0; n < b.length; ) try { n += Os.sendto(f, b, n, b.length - n, DONTWAIT | NOSIGNAL, null, 0); } catch (ErrnoException e) { if (e.errno != OsConstants.EAGAIN) throw e; await(f, OsConstants.POLLOUT); }
    }
    private String ask(String q, LocalSocket c) {
        String[] w = q.split(" ", 2);
        try {
            switch (w[0]) {
                case "who": { Credentials k = c.getPeerCredentials(); return k.getUid() + " " + k.getGid(); }
                case "process": return Process.myPid() + " " + Application.getProcessName() + " " + getContext().getPackageName() + " " + getTargetContext().getPackageName() + " " + getTargetContext().getApplicationContext().getClass().getSimpleName();
                case "tree": { StringBuilder s = new StringBuilder(); AccessibilityNodeInfo r = root(); s.append(r.getPackageName()); all(r, n -> { if (n.getText() != null && n.getText().length() > 0) s.append('|').append(n.getText()); }); return s.toString(); }
                case "ids": { StringBuilder s = new StringBuilder(); all(root(), n -> { if (n.getViewIdResourceName() != null) s.append(n.getViewIdResourceName()).append(' '); }); return s.toString(); }
                case "sees": { android.content.pm.PackageManager m = getContext().getPackageManager(); boolean y; try { m.getPackageInfo(w[1], 0); y = true; } catch (android.content.pm.PackageManager.NameNotFoundException e) { y = false; } return (m.getLaunchIntentForPackage(w[1]) != null) + " " + y; }
                // tools do this so that their side forgets what it knows about views
                case "forget": try { getUiAutomation().setServiceInfo(null); return "taken"; } catch (NullPointerException e) { return "refused"; }
                case "open": getContext().startActivity(getContext().getPackageManager().getLaunchIntentForPackage(w[1])); return "opens";
                // one has been told to go, and the next one is asked for before it has gone
                case "instead": { String[] p = w[1].split(" "); try (InputStream i = new ParcelFileDescriptor.AutoCloseInputStream(getUiAutomation().executeShellCommand("am force-stop " + p[0]))) { while (i.read() >= 0) { } } return ask("open " + p[1], null); }
                // by what stands on it, for whoever knows no names of views
                case "click": case "hold": return "" + root().findAccessibilityNodeInfosByText(w[1]).get(0).performAction(q.startsWith("hold") ? AccessibilityNodeInfo.ACTION_LONG_CLICK : AccessibilityNodeInfo.ACTION_CLICK);
                // does the view with this description say that something in it is another one after this command? Tools wait for that, and forget what they knew
                case "changes": { String[] p = w[1].split(" ", 2); return "" + (getUiAutomation().executeAndWaitForEvent(() -> getUiAutomation().executeShellCommand(p[1]), e -> e.getEventType() == AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED && (e.getContentChangeTypes() & AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE) != 0 && p[0].contentEquals(e.getContentDescription() == null ? "" : e.getContentDescription()), 5000) != null); }
                case "press": return "" + root().findAccessibilityNodeInfosByViewId(w[1]).get(0).performAction(AccessibilityNodeInfo.ACTION_CLICK);
                case "tap": { String[] p = w[1].split(" "); long t = SystemClock.uptimeMillis(); boolean y = true; for (int a = 0; a < 2; a++) { MotionEvent e = MotionEvent.obtain(t, SystemClock.uptimeMillis(), a, Float.parseFloat(p[0]), Float.parseFloat(p[1]), 0); e.setSource(InputDevice.SOURCE_TOUCHSCREEN); y &= getUiAutomation().injectInputEvent(e, true); } return "" + y; }
                case "swipe": {
                    String[] p = w[1].split(" "); float x = Float.parseFloat(p[0]), y = Float.parseFloat(p[1]), z = Float.parseFloat(p[2]); long t = SystemClock.uptimeMillis(); boolean r = true;
                    for (int i = 0; i < 10; i++) { MotionEvent e = MotionEvent.obtain(t, SystemClock.uptimeMillis(), i == 0 ? 0 : i == 9 ? 1 : 2, x, y + (z - y) * i / 9, 0); e.setSource(InputDevice.SOURCE_TOUCHSCREEN); r &= getUiAutomation().injectInputEvent(e, true); }
                    return "" + r;
                }
                // tools often look for a moment at what a key has done before they answer
                case "key": { String[] p = w[1].split(" "); long t = SystemClock.uptimeMillis(); boolean y = true; for (int a = 0; a < 2; a++) y &= getUiAutomation().injectInputEvent(new KeyEvent(t, SystemClock.uptimeMillis(), a, Integer.parseInt(p[0]), 0), true); if (p.length > 1) SystemClock.sleep(Integer.parseInt(p[1])); return "" + y; }
                case "write": { AccessibilityNodeInfo f = field(root()); Bundle b = new Bundle(); b.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, w[1]); return "" + (f.performAction(AccessibilityNodeInfo.ACTION_FOCUS) | f.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, b)); }
                case "picture": { Bitmap b = getUiAutomation().takeScreenshot(); return b.getWidth() + "x" + b.getHeight(); }
                case "much": { char[] a = new char[Integer.parseInt(w[1])]; java.util.Arrays.fill(a, 'x'); return new String(a); }
                // files that nobody closes: this ends before it has done so
                case "leave": for (int n = Integer.parseInt(w[1]); n > 0; n--) new FileInputStream(getContext().getPackageCodePath()); return "left";
                case "fall": new Thread(() -> { throw new IllegalStateException("falls"); }).start(); return "falls";
                default: return q;
            }
        } catch (Exception e) { return e.toString(); }
    }
    private AccessibilityNodeInfo root() { AccessibilityNodeInfo r = null; for (int i = 0; i < 30 && r == null; i++) { r = getUiAutomation().getRootInActiveWindow(); if (r == null) SystemClock.sleep(100); } return r; }
    private static void all(AccessibilityNodeInfo n, java.util.function.Consumer<AccessibilityNodeInfo> c) { c.accept(n); for (int i = 0; i < n.getChildCount(); i++) { AccessibilityNodeInfo k = n.getChild(i); if (k != null) all(k, c); } }
    private static AccessibilityNodeInfo field(AccessibilityNodeInfo n) { if (n.isEditable()) return n; for (int i = 0; i < n.getChildCount(); i++) { AccessibilityNodeInfo k = n.getChild(i), f = k == null ? null : field(k); if (f != null) return f; } return null; }
}
