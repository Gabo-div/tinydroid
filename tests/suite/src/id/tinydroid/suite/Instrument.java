package id.tinydroid.suite;

import android.app.*;
import android.content.Intent;
import android.graphics.*;
import android.os.*;
import android.provider.Settings;
import android.view.*;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.Callable;

/**
 * The app as its own tests see it: they start in the place of its first screen (`am instrument`), and have fingers, a keyboard, eyes and a shell.
 * What comes out is a line for each, like that of `Suite`.
 */
public class Instrument extends Instrumentation {
    /** A line to write in, a button, and a field that remembers where a finger went */
    public static class Screen extends Activity {
        EditText text; Button b; View field; int clicks; VelocityTracker v; float vx, vy, most; final StringBuilder touched = new StringBuilder(); final StringBuilder keys = new StringBuilder();
        @Override protected void onCreate(Bundle s) {
            super.onCreate(s); LinearLayout l = new LinearLayout(this); l.setOrientation(LinearLayout.VERTICAL); l.setFitsSystemWindows(true); text = new EditText(this); l.addView(text); b = new Button(this); b.setText("Press"); b.setAllCaps(false); b.setOnClickListener(x -> clicks++); l.addView(b);
            field = new View(this) { @Override public boolean onTouchEvent(MotionEvent e) {
                int a = e.getActionMasked(); if (a == MotionEvent.ACTION_DOWN) { v = VelocityTracker.obtain(); touched.setLength(0); } v.addMovement(e); touched.append(a); if (a == MotionEvent.ACTION_MOVE) most = Math.max(most, e.getHistorySize());
                if (a == MotionEvent.ACTION_UP) { v.computeCurrentVelocity(1000); vx = v.getXVelocity(); vy = v.getYVelocity(); v.recycle(); } return true;
            } };
            field.setBackgroundColor(0xff2060c0); l.addView(field, new LinearLayout.LayoutParams(-1, -1)); setContentView(l);
        }
        @Override public boolean onKeyDown(int c, KeyEvent e) { keys.append(KeyEvent.keyCodeToString(c).substring(8)).append(' '); return super.onKeyDown(c, e); }
    }
    /** Its window stays empty for as long as it wants, as that of Flutter until its engine has made a picture. */
    public static class Empty extends Activity {
        static volatile boolean ready;
        @Override protected void onCreate(Bundle s) { super.onCreate(s); View v = new View(this); v.setBackgroundColor(0xff00aa55); setContentView(v); getWindow().setBackgroundDrawable(null); v.getViewTreeObserver().addOnPreDrawListener(() -> ready); }
    }
    /** As React Native makes it: it lies behind the bars, stays the same when the screen becomes another one, and asks what covers it. */
    public static class Behind extends Activity {
        View v; int backs; volatile WindowInsets told; final StringBuffer touched = new StringBuffer();
        @Override protected void onCreate(Bundle s) {
            super.onCreate(s); getWindow().setDecorFitsSystemWindows(false); getWindow().setNavigationBarColor(0);
            v = new View(this) { @Override public boolean onTouchEvent(MotionEvent e) { touched.append(e.getActionMasked()); return true; } };
            v.setOnApplyWindowInsetsListener((x, i) -> told = i); v.setBackgroundColor(0xff2060c0); setContentView(v);
        }
        @Override public void onBackPressed() { backs++; }
        int dp(int n) { return Math.round(n * getResources().getDisplayMetrics().density); }
        int own(String name, String type) { return getResources().getIdentifier(name, type, "android"); }
    }
    interface T { void run() throws Exception; }
    int bad, good;
    static void eq(Object a, Object b) { Suite.eq(a, b); }
    void test(String n, T t) {
        String r; try { t.run(); r = "ok"; good++; } catch (Throwable e) { StringWriter w = new StringWriter(); e.printStackTrace(new PrintWriter(w)); r = "FAILED " + w; bad++; }
        Bundle b = new Bundle(); b.putString(REPORT_KEY_STREAMRESULT, "\n" + n + ": " + r); sendStatus(0, b);
    }
    @Override public void onCreate(Bundle a) { super.onCreate(a); args = a; start(); }
    Bundle args;
    String shell(String c) throws IOException { try (InputStream i = new ParcelFileDescriptor.AutoCloseInputStream(getUiAutomation().executeShellCommand(c))) { return new String(Suite.all(i)).trim(); } }
    /** A finger goes from one place to another in a straight line, a step each 10 ms. */
    void drag(float x, float y, float dx, float dy, int n) {
        long t = SystemClock.uptimeMillis(); sendPointerSync(MotionEvent.obtain(t, t, MotionEvent.ACTION_DOWN, x, y, 0));
        for (int i = 1; i <= n; i++) sendPointerSync(MotionEvent.obtain(t, t + i * 10, MotionEvent.ACTION_MOVE, x + dx * i, y + dy * i, 0)); sendPointerSync(MotionEvent.obtain(t, t + n * 10, MotionEvent.ACTION_UP, x + dx * n, y + dy * n, 0));
    }
    @Override public void onStart() {
        super.onStart();
        Screen[] l = { null };
        test("starts where the tests want", () -> {
            eq(args.getString("word"), "one two"); l[0] = (Screen) startActivitySync(new Intent(getTargetContext(), Screen.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); waitForIdleSync(); eq(l[0].hasWindowFocus(), true); eq(getContext().getPackageName(), "id.tinydroid.suite");
        });
        test("typed", () -> {
            Screen a = l[0]; runOnMainSync(() -> a.text.requestFocus()); sendStringSync("Hello, Budi!"); eq(a.text.getText().toString(), "Hello, Budi!"); sendKeyDownUpSync(KeyEvent.KEYCODE_DEL); sendCharacterSync(KeyEvent.KEYCODE_A); eq(a.text.getText().toString(), "Hello, Budia");
            // letters with signs are typed with a dead key first; what nobody wants comes to the activity
            KeyCharacterMap k = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD); eq(KeyCharacterMap.getDeadChar('´', 'e'), (int) 'é'); eq(k.get(KeyEvent.KEYCODE_2, KeyEvent.META_SHIFT_ON), (int) '@'); eq(k.getNumber(KeyEvent.KEYCODE_7), '7'); eq(k.getDisplayLabel(KeyEvent.KEYCODE_Q), 'Q');
            sendKeyDownUpSync(KeyEvent.KEYCODE_F5); eq(a.keys.toString().contains("F5 "), true); sendKeyDownUpSync(KeyEvent.KEYCODE_TAB); boolean[] f = { true }; runOnMainSync(() -> f[0] = a.text.hasFocus()); eq(f[0], false);
        });
        test("touched", () -> {
            Screen a = l[0]; int[] at = new int[2]; a.b.getLocationOnScreen(at); float x = at[0] + 20, y = at[1] + 20; long t = SystemClock.uptimeMillis();
            sendPointerSync(MotionEvent.obtain(t, t, MotionEvent.ACTION_DOWN, x, y, 0)); sendPointerSync(MotionEvent.obtain(t, t + 40, MotionEvent.ACTION_UP, x, y, 0)); waitForIdleSync(); eq(a.clicks, 1);
            // 10 and 5 pixels every 10 ms are 1000 and 500 a second
            a.field.getLocationOnScreen(at); drag(at[0] + 50, at[1] + 50, 10, 5, 20); eq(a.touched.charAt(0) + "" + a.touched.charAt(a.touched.length() - 1), "01"); if (Math.abs(a.vx - 1000) > 5 || Math.abs(a.vy - 500) > 5) eq(a.vx + " " + a.vy, "1000 500");
            // a finger that rests at the end does not throw anything; the device says so itself when a mouse does
            t = SystemClock.uptimeMillis(); x = at[0] + 50; y = at[1] + 50; sendPointerSync(MotionEvent.obtain(t, t, 0, x, y, 0)); for (int i = 1; i < 9; i++) sendPointerSync(MotionEvent.obtain(t, t + i * 10, 2, x + i * 20, y, 0)); sendPointerSync(MotionEvent.obtain(t, t + 300, 2, x + 160, y, 0)); sendPointerSync(MotionEvent.obtain(t, t + 301, 1, x + 160, y, 0)); eq(a.vx, 0f);
            shell("input motionevent DOWN " + (int) x + " " + (int) y); for (int i = 1; i < 9; i++) { shell("input motionevent MOVE " + (int) (x + i * 20) + " " + (int) y); Thread.sleep(8); } Thread.sleep(60); shell("input motionevent UP " + (int) (x + 160) + " " + (int) y); waitForIdleSync(); eq(a.touched.toString().endsWith("21"), true); eq(a.vx, 0f);
        });
        test("seen", () -> {
            Screen a = l[0]; UiAutomation u = getUiAutomation(); AccessibilityNodeInfo r = u.getRootInActiveWindow(); eq(r.getPackageName().toString(), "id.tinydroid.suite"); List<AccessibilityNodeInfo> f = r.findAccessibilityNodeInfosByText("Press"); eq(f.size(), 1); eq(f.get(0).getClassName().toString(), "android.widget.Button");
            int c = a.clicks; eq(f.get(0).performAction(AccessibilityNodeInfo.ACTION_CLICK), true); waitForIdleSync(); eq(a.clicks, c + 1); Rect q = new Rect(); f.get(0).getBoundsInScreen(q); int[] at = new int[2]; a.b.getLocationOnScreen(at); eq(q.left + " " + q.top, at[0] + " " + at[1]);
            a.field.getLocationOnScreen(at); Bitmap b = u.takeScreenshot(); eq(b.getPixel(at[0] + 9, at[1] + 9), 0xff2060c0);
        });
        test("what a slow activity shows first", () -> {
            Empty.ready = false; UiAutomation u = getUiAutomation(); int bar = l[0].getWindow().getDecorView().getRootWindowInsets().getInsets(WindowInsets.Type.navigationBars()).bottom; Activity[] a = { null }; ActivityMonitor m = addMonitor(Empty.class.getName(), null, false);
            l[0].startActivity(new Intent(l[0], Empty.class)); a[0] = waitForMonitorWithTimeout(m, 5000);
            // the background of the theme that its manifest names is there, whatever the activity has done with its window since
            Bitmap b = null; for (int i = 0; i < 60 && (b == null || b.getPixel(20, b.getHeight() - bar - 20) != 0xff336699); i++) { SystemClock.sleep(50); b = u.takeScreenshot(); }
            eq(Integer.toHexString(b.getPixel(20, b.getHeight() - bar - 20)), "ff336699"); eq(Integer.toHexString(b.getPixel(b.getWidth() / 2, b.getHeight() / 2)), "ffcc3300");
            Empty.ready = true; runOnMainSync(() -> a[0].getWindow().getDecorView().invalidate());
            for (int i = 0; i < 60 && b.getPixel(20, b.getHeight() - bar - 20) != 0xff00aa55; i++) { SystemClock.sleep(50); b = u.takeScreenshot(); }
            eq(Integer.toHexString(b.getPixel(20, b.getHeight() - bar - 20)), "ff00aa55"); eq(Integer.toHexString(b.getPixel(b.getWidth() / 2, b.getHeight() / 2)), "ff00aa55");
            runOnMainSync(() -> a[0].finish()); waitForIdleSync();
        });
        test("told to the shell", () -> {
            eq(shell("id").startsWith("uid=2000(shell)"), true); eq(shell("echo one two"), "one two"); eq(shell("settings put global test 5"), ""); eq(Settings.Global.getInt(getTargetContext().getContentResolver(), "test"), 5); eq(shell("settings get global test"), "5"); eq(shell("settings delete global test"), "Deleted 1 rows");
            eq(shell("appops set id.tinydroid.suite WRITE_SETTINGS allow"), ""); eq(Settings.System.canWrite(getTargetContext()), true); Settings.System.putInt(getTargetContext().getContentResolver(), "screen_brightness", 77); eq(shell("settings get system screen_brightness"), "77"); shell("appops set id.tinydroid.suite WRITE_SETTINGS default"); eq(Settings.System.canWrite(getTargetContext()), false);
            for (int i = 0; i < 12; i++) eq(shell("echo " + i), "" + i); eq(shell("pm path id.tinydroid.suite"), "package:" + getTargetContext().getPackageCodePath());
        });
        Behind[] f = { null }; String way = "settings put secure navigation_mode ";
        test("what an app knows of the bar", () -> {
            Behind a = f[0] = (Behind) startActivitySync(new Intent(getTargetContext(), Behind.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); waitForIdleSync(); Point p = new Point(), q = new Point(); a.getWindowManager().getDefaultDisplay().getRealSize(p);
            // while it runs somebody chooses buttons, none, and what one swipes up from
            for (int k : new int[] { 0, -1, 2 }) {
                int bar = a.dp(k == 0 ? 48 : k == 2 ? 16 : 0); shell(way + k); Fingers.until(() -> a.told.getInsets(WindowInsets.Type.navigationBars()).bottom == bar && a.v.getHeight() == p.y, "a bar of " + bar); waitForIdleSync(); WindowInsets i = a.v.getRootWindowInsets();
                // this is the safe area of React Native
                eq(i.getInsets(WindowInsets.Type.statusBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.navigationBars() | WindowInsets.Type.captionBar()), Insets.of(0, a.dp(24), 0, bar)); eq(i.getStableInsetBottom(), bar);
                eq(i.getInsets(WindowInsets.Type.tappableElement()).bottom, k == 0 ? bar : 0); eq(i.getInsets(WindowInsets.Type.mandatorySystemGestures()).bottom, k == 2 ? 2 * bar : bar);
                Insets g = i.getInsets(WindowInsets.Type.systemGestures()); eq(g.left + " " + g.right + " " + g.bottom, k == 2 ? a.dp(24) + " " + a.dp(24) + " " + 2 * bar : "0 0 " + bar);
                // and this is where others look
                Rect r = new Rect(); runOnMainSync(() -> { a.v.getWindowVisibleDisplayFrame(r); a.getWindowManager().getDefaultDisplay().getSize(q); }); eq(r.bottom + " " + q.y, p.y - bar + " " + (p.y - bar)); android.content.res.Resources s = a.getResources();
                eq(s.getDimensionPixelSize(a.own("navigation_bar_height", "dimen")), bar); eq(s.getInteger(a.own("config_navBarInteractionMode", "integer")), k == 2 ? 2 : 0); eq(s.getBoolean(a.own("config_showNavigationBar", "bool")), k >= 0); eq(s.getConfiguration().screenHeightDp, (p.y - a.dp(24) - bar) * 160 / s.getDisplayMetrics().densityDpi);
            }
            eq(a.isDestroyed(), false);
        });
        test("a finger that comes in from a side", () -> {
            Behind a = f[0]; int w = a.v.getWidth(), y = a.v.getHeight() / 2; float u = a.getResources().getDisplayMetrics().density; Runnable anew = () -> { waitForIdleSync(); a.backs = 0; a.touched.setLength(0); };
            anew.run(); drag(2, y, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 1); eq(a.touched.charAt(0) + "" + a.touched.charAt(a.touched.length() - 1) + a.touched.indexOf("1"), "03-1");
            drag(w - 2, y, -10 * u, u, 12); waitForIdleSync(); eq(a.backs, 2);
            // not far enough, turned round, downwards, from further inside, and one that has rested first
            anew.run(); drag(2, y, u, 0, 10); waitForIdleSync(); eq(a.backs, 0);
            long t = SystemClock.uptimeMillis(); sendPointerSync(MotionEvent.obtain(t, t, 0, 2, y, 0)); for (int i = 1; i < 30; i++) sendPointerSync(MotionEvent.obtain(t, t + i * 8, 2, 2 + (i < 15 ? i : 30 - i) * 8 * u, y, 0)); sendPointerSync(MotionEvent.obtain(t, t + 240, 1, 2 + 8 * u, y, 0)); waitForIdleSync(); eq(a.backs, 0);
            anew.run(); drag(2, y, 4 * u, 10 * u, 12); waitForIdleSync(); eq(a.backs, 0); eq(a.touched.toString().endsWith("21"), true);
            anew.run(); drag(30 * u, y, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 0); eq(a.touched.toString().endsWith("21"), true);
            anew.run(); t = SystemClock.uptimeMillis(); sendPointerSync(MotionEvent.obtain(t, t, 0, 2, y, 0)); for (int i = 1; i < 12; i++) sendPointerSync(MotionEvent.obtain(t, t + 400 + i * 10, 2, 2 + i * 10 * u, y, 0)); sendPointerSync(MotionEvent.obtain(t, t + 520, 1, 2 + 110 * u, y, 0)); waitForIdleSync(); eq(a.backs, 0); eq(a.touched.toString().endsWith("21"), true);
            // an app may keep a part of the side for itself, but no more than 200 dp of it: the lowest ones
            runOnMainSync(() -> a.v.setSystemGestureExclusionRects(Arrays.asList(new Rect(0, y - a.dp(50), a.dp(40), y + a.dp(50))))); anew.run(); drag(2, y, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 0); eq(a.touched.toString().endsWith("21"), true); drag(2, y + 60 * u, 10 * u, 0, 12); drag(w - 2, y, -10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 2);
            runOnMainSync(() -> a.v.setSystemGestureExclusionRects(Arrays.asList(new Rect(0, y - a.dp(150), a.dp(40), y + a.dp(150))))); anew.run(); drag(2, y + 100 * u, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 0); drag(2, y - 100 * u, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 1); runOnMainSync(() -> a.v.setSystemGestureExclusionRects(new ArrayList<>()));
            // where the bar is hidden there is no such thing, and with buttons neither
            runOnMainSync(() -> a.v.getWindowInsetsController().hide(WindowInsets.Type.navigationBars())); Fingers.until(() -> !a.v.getRootWindowInsets().isVisible(WindowInsets.Type.navigationBars()), "no bar"); anew.run(); drag(2, y, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 0);
            runOnMainSync(() -> a.v.getWindowInsetsController().show(WindowInsets.Type.navigationBars())); Fingers.until(() -> a.v.getRootWindowInsets().isVisible(WindowInsets.Type.navigationBars()), "the bar"); shell(way + 0); Fingers.until(() -> a.told.getInsets(WindowInsets.Type.navigationBars()).bottom == a.dp(48), "buttons"); anew.run(); drag(2, y, 10 * u, 0, 12); waitForIdleSync(); eq(a.backs, 0);
        });
        test("buttons in the bar", () -> {
            Behind a = f[0]; float u = a.getResources().getDisplayMetrics().density, x = a.v.getWidth() / 2f - 120 * u, y = a.v.getHeight() - 24 * u; waitForIdleSync(); a.backs = 0; a.touched.setLength(0);
            // the page behind hears nothing of it
            drag(x, y, 0, 0, 3); waitForIdleSync(); eq(a.backs + "" + a.touched, "1");
            // one that leaves the button has thought better of it, and one that comes from the page belongs to that
            drag(x, y, 0, -10 * u, 6); drag(x, y, 10 * u, 0, 12); drag(x - 40 * u, y, 0, 0, 0); waitForIdleSync(); eq(a.backs + "" + a.touched, "2"); drag(x, y - 60 * u, 0, 10 * u, 6); waitForIdleSync(); eq(a.backs, 2); eq(a.touched.charAt(0) + "" + a.touched.charAt(a.touched.length() - 1), "01");
            // they are light on something dark, until the page says that it is light there, or that it needs nothing behind them. What one swipes up from needs nothing in any case
            int at = a.v.getHeight() - 4; Callable<String> look = () -> { Bitmap b = getUiAutomation().takeScreenshot(); int ring = b.getPixel(a.v.getWidth() / 2, Math.round(y + 7 * u)), below = b.getPixel(4, at); return (Color.luminance(ring) > Color.luminance(0xff2060c0) ? "light on " : "dark on ") + (below == 0xff2060c0 ? "the page" : Color.luminance(below) > Color.luminance(0xff2060c0) ? "light" : "dark"); };
            eq(look.call(), "light on dark"); runOnMainSync(() -> a.v.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR)); Fingers.until(() -> look.call().equals("dark on light"), "dark buttons");
            runOnMainSync(() -> a.getWindow().setNavigationBarContrastEnforced(false)); Fingers.until(() -> look.call().equals("dark on the page"), "the page behind them"); runOnMainSync(() -> { a.v.setSystemUiVisibility(0); a.getWindow().setNavigationBarContrastEnforced(true); }); Fingers.until(() -> look.call().equals("light on dark"), "light ones again");
            shell(way + 2); Fingers.until(() -> look.call().endsWith("the page"), "a bar that one sees through");
        });
        String cut = "settings put secure display_cutout ";
        test("a screen that something is cut out of", () -> {
            Behind a = f[0]; View v = a.v; Point p = new Point(), q = new Point(); Display d = a.getWindowManager().getDefaultDisplay(); d.getRealSize(p); int foot = a.dp(16), dpi = a.getResources().getDisplayMetrics().densityDpi;
            for (String k : new String[] { "hole", "notch", "none" }) {
                int far = a.dp(k.equals("hole") ? 40 : k.equals("notch") ? 48 : 0), half = a.dp(k.equals("hole") ? 16 : 48), bar = Math.max(far, a.dp(24)); shell(cut + k); Fingers.until(() -> a.told.getInsets(WindowInsets.Type.statusBars()).top == bar, "a bar of " + bar); waitForIdleSync();
                // the page goes on behind it, and knows where it is
                WindowInsets i = v.getRootWindowInsets(); DisplayCutout c = i.getDisplayCutout(); eq(v.getHeight(), p.y); eq(i.getInsets(WindowInsets.Type.displayCutout()), Insets.of(0, far, 0, 0)); eq(i.getStableInsetTop(), bar); eq(c == null, far == 0); eq(d.getCutout(), c);
                if (c != null) { eq(c.getSafeInsetTop(), far); eq(c.getBoundingRects(), Arrays.asList(new Rect(p.x / 2 - half, 0, p.x / 2 + half, far))); }
                runOnMainSync(() -> d.getSize(q)); eq(q.y, p.y - foot - far); android.content.res.Resources s = a.getResources(); eq(s.getDimensionPixelSize(a.own("status_bar_height", "dimen")), bar); eq(s.getConfiguration().screenHeightDp, (p.y - bar - foot) * 160 / dpi);
                // nobody can see anything there
                eq(getUiAutomation().takeScreenshot().getPixel(p.x / 2, a.dp(20)) == 0xff000000, far > 0);
            }
            eq(a.isDestroyed(), false);
        });
        test("who may draw beside it", () -> {
            Behind a = f[0]; View v = a.v; Window w = a.getWindow(); Point p = new Point(); a.getWindowManager().getDefaultDisplay().getRealSize(p); int far = a.dp(48), bar = a.dp(24); int[] at = new int[2]; shell(cut + "notch"); Fingers.until(() -> a.told.getInsets(WindowInsets.Type.displayCutout()).top == far, "a notch");
            Callable<String> place = () -> { runOnMainSync(() -> v.getLocationOnScreen(at)); return at[0] + " " + at[1] + " " + v.getWidth() + " " + v.getHeight(); }; Callable<Insets> covered = () -> v.getRootWindowInsets().getInsets(WindowInsets.Type.statusBars() | WindowInsets.Type.displayCutout());
            java.util.function.IntConsumer mode = m -> runOnMainSync(() -> { WindowManager.LayoutParams x = w.getAttributes(); x.layoutInDisplayCutoutMode = m; w.setAttributes(x); }); int plain = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_DEFAULT, edges = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES, never = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER;
            String all = "0 0 " + p.x + " " + p.y, below = "0 " + far + " " + p.x + " " + (p.y - far); eq(place.call(), all);
            mode.accept(never); Fingers.until(() -> place.call().equals(below), "the part below it"); eq(covered.call(), Insets.NONE); mode.accept(plain); Fingers.until(() -> place.call().equals(all), "all of it");
            // without the bar there is no reason to be there, except for who says so
            runOnMainSync(() -> w.addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)); Fingers.until(() -> place.call().equals(below), "the part below it, without a bar"); eq(covered.call(), Insets.NONE);
            mode.accept(edges); Fingers.until(() -> place.call().equals(all), "all of it, without a bar"); eq(covered.call(), Insets.of(0, far, 0, 0)); eq(v.getRootWindowInsets().getInsets(WindowInsets.Type.statusBars()), Insets.NONE);
            // the device lies: it is at the left, or at the right
            for (int k : new int[] { 1, 3 }) {
                boolean left = k == 1; shell("settings put system user_rotation " + k); mode.accept(edges); String wide = "0 0 " + p.y + " " + p.x, beside = (left ? far : 0) + " 0 " + (p.y - far) + " " + p.x; Insets side = Insets.of(left ? far : 0, 0, left ? 0 : far, 0);
                Fingers.until(() -> place.call().equals(wide) && covered.call().equals(side), "the side " + k); eq(v.getRootWindowInsets().getDisplayCutout().getBoundingRects(), Arrays.asList(new Rect(left ? 0 : p.y - far, p.x / 2 - far, left ? far : p.y, p.x / 2 + far))); eq(getUiAutomation().takeScreenshot().getPixel(left ? 20 : p.y - 20, p.x / 2), 0xff000000);
                mode.accept(plain); Fingers.until(() -> place.call().equals(beside), "what lies beside it " + k); eq(covered.call(), Insets.NONE);
            }
            runOnMainSync(() -> w.clearFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)); Fingers.until(() -> covered.call().equals(Insets.of(0, bar, 0, 0)), "the bar of a device that lies"); eq(v.getWidth(), p.y - far);
            shell("settings put system user_rotation 0"); shell(cut + "none"); Fingers.until(() -> place.call().equals(all) && covered.call().equals(Insets.of(0, bar, 0, 0)), "as it was");
        });
        Bundle b = new Bundle(); b.putString(REPORT_KEY_STREAMRESULT, "\n" + good + " ok, " + bad + " failed"); finish(Activity.RESULT_OK, b);
    }
}
