// Some texts follow Android (Apache-2.0), see NOTICE
package tinydroid;

import android.app.*;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.*;
import android.os.*;
import android.util.Log;
import android.util.proto.ProtoOutputStream;
import android.view.KeyEvent;
import java.io.*;
import java.util.*;

/**
 * `am instrument`: an app is started by its own tests instead of its first screen. The process that was asked for it is gone by the time they
 * run, so what they say goes to a file, and adb reads it there; the log has it as well. Tests of a package without a screen begin beside the app in front (Realm.beside):
 * what they say goes to whoever has asked for them, at once, and to nobody else, since it may be meant for him alone.
 */
final class Probe extends IInstrumentationWatcher.Stub {
    static final String START = "tinydroid.instrument", FORM = "tinydroid.form", STILL = "tinydroid.still";
    /** What has been said since the start, in pieces with their length before them. The last one is empty. */
    static final File SAID = new File("/data/system/instrument");
    /** The one that runs now, or null */
    static Probe now;
    final ComponentName name;
    final Bundle args;
    /** As the options of `am instrument` say it: "-r" all that there is, "-m" the same as a protocol buffer, null what people read */
    private final String form;
    final boolean still;
    private boolean over;
    private OutputStream out;
    /** Beside the app: the package that has nothing to show, its file, and who hears what is said, null if nobody waits */
    final ApplicationInfo on;
    private final String file;
    private final Adb to;
    /** And what its manifest says: which others it sees goes by that, not by that of the app */
    PackageParser.Package own;
    volatile Queries queries;

    private Probe(ComponentName n, Bundle b) { this(n, b, null, null, null); }
    Probe(ComponentName n, Bundle b, ApplicationInfo on, String file, Adb to) {
        name = n; this.on = on; this.file = file; this.to = to;
        args = b == null ? new Bundle() : new Bundle(b);
        form = args.getString(FORM);
        args.remove(FORM);
        still = args.getBoolean(STILL);
        args.remove(STILL);
    }
    /** Do any running tests want animations off? */
    static boolean still() { return now != null && now.still || Realm.still(); }
    /** Is this what the app was started for? */
    static Probe asked(String uri) {
        if (!uri.contains("action=" + START)) return null;
        try {
            Intent i = Intent.parseUri(uri, Intent.URI_INTENT_SCHEME);
            return now = new Probe(i.getComponent(), i.getExtras());
        } catch (java.net.URISyntaxException e) { return null; }
    }
    /** What an app has to start its tests with; null if there is none of this name. */
    static InstrumentationInfo info(ComponentName n) { return n == null ? null : Pm.get().getInstrumentationInfo(n, 0); }
    private void say(String s) { if (s.isEmpty()) return; if (on == null) for (String l : s.split("\n")) Log.i("instrument", l); say(s.getBytes()); }
    private synchronized void say(byte[] b) {
        if (on != null) { if (to != null) to.tell(b); return; }
        int n = b.length;
        byte[] a = Arrays.copyOf(new byte[] { (byte) n, (byte) (n >> 8), (byte) (n >> 16), (byte) (n >> 24) }, 4 + n);
        System.arraycopy(b, 0, a, 4, n);
        try { if (out == null) out = new FileOutputStream(SAID); out.write(a); out.flush(); } catch (IOException e) { Log.w("tinydroid", "instrument", e); }
    }
    // ---- instrumentation_data.proto of Android: Session has test_status = 1 and session_status = 2; both of these have result_code = 3 and results = 4, and the latter
    // status_code = 1 (finished, aborted) and error_text = 2 ----
    private static long field(int n, long type) { return ProtoOutputStream.makeFieldId(n, type | (type == ProtoOutputStream.FIELD_TYPE_MESSAGE && n == 1 ? ProtoOutputStream.FIELD_COUNT_REPEATED : ProtoOutputStream.FIELD_COUNT_SINGLE)); }
    private static byte[] proto(boolean last, int code, Bundle b) {
        ProtoOutputStream o = new ProtoOutputStream();
        long t = o.start(field(last ? 2 : 1, ProtoOutputStream.FIELD_TYPE_MESSAGE));
        if (last) o.write(field(1, ProtoOutputStream.FIELD_TYPE_ENUM), 0);
        o.write(field(3, ProtoOutputStream.FIELD_TYPE_SINT32), code);
        bundle(o, 4, b);
        o.end(t);
        return o.getBytes();
    }
    static byte[] aborted(String why) {
        ProtoOutputStream o = new ProtoOutputStream();
        long t = o.start(field(2, ProtoOutputStream.FIELD_TYPE_MESSAGE));
        o.write(field(1, ProtoOutputStream.FIELD_TYPE_ENUM), 1);
        o.write(field(2, ProtoOutputStream.FIELD_TYPE_STRING), why);
        o.end(t);
        return o.getBytes();
    }
    private static void bundle(ProtoOutputStream o, int n, Bundle b) {
        if (b == null) return;
        long t = o.start(field(n, ProtoOutputStream.FIELD_TYPE_MESSAGE));
        for (String k : new TreeSet<>(b.keySet())) {
            long e = o.start(field(1, ProtoOutputStream.FIELD_TYPE_MESSAGE));
            o.write(field(1, ProtoOutputStream.FIELD_TYPE_STRING), k);
            Object v = b.get(k);
            if (v instanceof Integer) o.write(field(3, ProtoOutputStream.FIELD_TYPE_SINT32), (Integer) v);
            else if (v instanceof Float) o.write(field(4, ProtoOutputStream.FIELD_TYPE_FLOAT), (Float) v);
            else if (v instanceof Double) o.write(field(5, ProtoOutputStream.FIELD_TYPE_DOUBLE), (Double) v);
            else if (v instanceof Long) o.write(field(6, ProtoOutputStream.FIELD_TYPE_SINT64), (Long) v);
            else if (v instanceof Bundle) bundle(o, 7, (Bundle) v);
            else if (v instanceof byte[]) o.write(field(8, ProtoOutputStream.FIELD_TYPE_BYTES), (byte[]) v);
            else if (v != null) o.write(field(2, ProtoOutputStream.FIELD_TYPE_STRING), v.toString());
            o.end(e);
        }
        o.end(t);
    }
    /** The words of `am instrument`: all that there is to say if -r was given, else what the tests have made to be read. */
    private void tell(String what, int code, Bundle b, String end) {
        if ("-m".equals(form)) { say(proto(end.isEmpty(), code, b)); return; }
        String s = form != null || b == null ? null : b.getString(Instrumentation.REPORT_KEY_STREAMRESULT);
        if (s != null) { say(end.isEmpty() ? s + "\n" : s); return; }
        StringBuilder o = new StringBuilder();
        if (b != null) for (String k : new TreeSet<>(b.keySet())) o.append("INSTRUMENTATION_").append(what).append(": ").append(k).append('=').append(b.get(k)).append('\n');
        say(o.append("INSTRUMENTATION_").append(end).append("CODE: ").append(code).append('\n').toString());
    }
    public void instrumentationStatus(ComponentName n, int code, Bundle b) { if (!over) tell("STATUS", code, b, "STATUS_"); }
    public void instrumentationFinished(ComponentName n, int code, Bundle b) { if (over) return; tell("RESULT", code, b, ""); end(); }
    /** The process of the app, or the one beside it, has died before the tests were done. */
    static void crashed(String why) { if (now != null) now.fell(why); }
    void fell(String why) {
        if (over) return;
        Bundle b = new Bundle();
        b.putString("shortMsg", "Process crashed."); if (why != null) b.putString("longMsg", why);
        tell("RESULT", 0, b, ""); end();
    }
    private void end() { over = true; if (on != null) return; say(new byte[0]); try { out.close(); } catch (IOException e) { } }
    /** Beside the app: nothing is left of it, and whoever waits for that goes on. */
    void gone() { fell(null); if (to != null) to.done(0); }
    /** Beside the app: the process is about to begin, and asks what there is in its packages. */
    void known() {
        try { own = Pm.get().read(file); if (!name.getPackageName().equals(on.packageName)) Pm.get().read(Apps.find(name.getPackageName()).file); } catch (Exception e) { throw new RuntimeException(e); }
    }

    /** Tests, and the shell, are programs: they use an app as soon as there is one. */
    static void robot() { String no = Sys.robot(); if (no != null) throw new SecurityException(no); }

    /** What a test can do that an app cannot: the hands of UiAutomation. */
    public abstract static class Hand extends IUiAutomationConnection.Stub {
        private android.accessibilityservice.IAccessibilityServiceClient who;
        public void connect(android.accessibilityservice.IAccessibilityServiceClient c, int flags) {
            if (c == null) throw new IllegalArgumentException("Client cannot be null!");
            if (who != null) throw new IllegalStateException("Already connected.");
            android.accessibilityservice.AccessibilityServiceInfo i = new android.accessibilityservice.AccessibilityServiceInfo();
            i.eventTypes = android.view.accessibility.AccessibilityEvent.TYPES_ALL_MASK;
            i.feedbackType = android.accessibilityservice.AccessibilityServiceInfo.FEEDBACK_GENERIC;
            i.flags |= android.accessibilityservice.AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS | android.accessibilityservice.AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS | android.accessibilityservice.AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS;
            Access.get().registerUiTestAutomationService(null, who = c, i, flags);
        }
        public void disconnect() { if (who == null) throw new IllegalStateException("Already disconnected."); Access.get().unregisterUiTestAutomationService(who); who = null; }
        public boolean injectInputEvent(android.view.InputEvent e, boolean wait) {
            robot();
            KeyEvent k = e instanceof KeyEvent ? (KeyEvent) e : null;
            // a helper beside the app goes home with this key; tests of the app would end there, for them nothing comes of it (Wm.pass)
            if (now == null && k != null && k.getKeyCode() == KeyEvent.KEYCODE_HOME) { int a = k.getAction(); new Handler(Boot.looper).post(() -> Wm.input(a, 0, 0, SystemClock.uptimeMillis() * 1000000, KeyEvent.KEYCODE_HOME, 0)); return true; }
            return Wm.get().inject(e, wait ? 2 : 0);
        }
        public boolean setRotation(int r) { if (r == UiAutomation.ROTATION_UNFREEZE) Wm.get().thawRotation(); else Wm.get().freezeRotation(r == UiAutomation.ROTATION_FREEZE_CURRENT ? -1 : r); return true; }
        public android.graphics.Bitmap takeScreenshot(android.graphics.Rect crop, int rotation) {
            int[] px;
            while ((px = Sys.screen()) == null) SystemClock.sleep(4);
            int[] d = Sys.display();
            return android.graphics.Bitmap.createBitmap(px, d[0], d[1], android.graphics.Bitmap.Config.ARGB_8888);
        }
        public void grantRuntimePermission(String pkg, String perm, int user) { change(pkg, perm, true); }
        public void revokeRuntimePermission(String pkg, String perm, int user) { change(pkg, perm, false); }
        private static void change(String pkg, String perm, boolean on) { if (pkg.equals(Pm.get().app.packageName)) if (on) Pm.granted.add(perm); else Pm.granted.remove(perm); }
        public void adoptShellPermissionIdentity(int uid, String[] perms) { Am.get().startDelegateShellPermissionIdentity(uid, perms); }
        public void dropShellPermissionIdentity() { Am.get().stopDelegateShellPermissionIdentity(); }
        /** The command belongs to the shell and not to the app. */
        public void executeShellCommand(String cmd, ParcelFileDescriptor sink, ParcelFileDescriptor source) {
            java.lang.Process p;
            ParcelFileDescriptor to, from;
            // whoever asks closes his ends as soon as he has asked
            try { to = sink.dup(); from = source == null ? null : source.dup(); } catch (IOException e) { throw new RuntimeException(e); }
            Sys.caller(android.os.Process.SHELL_UID);
            try { p = Runtime.getRuntime().exec(cmd); } catch (IOException e) { throw new RuntimeException("Error running shell command '" + cmd + "'", e); } finally { Sys.caller(0); }
            new Thread(() -> { pass(p.getInputStream(), new ParcelFileDescriptor.AutoCloseOutputStream(to)); p.destroy(); }, "UiAutomation").start();
            if (from != null) new Thread(() -> pass(new ParcelFileDescriptor.AutoCloseInputStream(from), p.getOutputStream()), "UiAutomation").start();
        }
        private static void pass(InputStream a, OutputStream z) { try (InputStream i = a; OutputStream o = z) { byte[] b = new byte[8192]; for (int n; (n = i.read(b)) > 0; ) { o.write(b, 0, n); o.flush(); } } catch (IOException e) { } }
    }

    /** Whom the app is for a while: the shell, which may do what the app may not. All of it, or these permissions. */
    static boolean shell;
    static Set<String> only;
    static boolean may(String perm) { return shell && (only == null || only.contains(perm)); }
}
