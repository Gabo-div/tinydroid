package id.tinydroid.suite;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Instrumentation;
import android.content.Intent;
import android.graphics.*;
import android.os.*;
import android.text.InputType;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import java.util.*;
import static id.tinydroid.suite.Fingers.*;
import static id.tinydroid.suite.Suite.eq;

/** What lies at the bottom of the screen: the bar there, the keyboard, and what windows do when it comes. */
final class Below {
    static final int IME = WindowInsets.Type.ime(), BAR = WindowInsets.Type.navigationBars();
    /** A field at the top, one for a number, and one at the very bottom */
    static EditText name, number, last;
    private static EditText field(Activity a, int type, int action) { EditText e = new EditText(a); e.setSingleLine(); e.setInputType(type); e.setImeOptions(action); return e; }
    static Activity form(Suite s, int mode) throws Exception {
        now = null; s.startActivity(new Intent(s, Here.class)); until(() -> now != null && now.hasWindowFocus(), "the form"); Activity a = now;
        ui(s, () -> {
            a.getWindow().setSoftInputMode(mode | WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN);
            LinearLayout l = new LinearLayout(a); l.setOrientation(LinearLayout.VERTICAL); l.setFocusableInTouchMode(true);
            l.addView(name = field(a, InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_WORDS, EditorInfo.IME_ACTION_NEXT));
            l.addView(number = field(a, InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL, EditorInfo.IME_ACTION_DONE));
            l.addView(new View(a), new LinearLayout.LayoutParams(-1, 0, 1));
            l.addView(last = field(a, InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, EditorInfo.IME_ACTION_DONE));
            a.setContentView(l); l.requestFocus();
        });
        until(() -> last.isLaidOut() && !last.isLayoutRequested(), "its fields"); return a;
    }
    static void over(Suite s, Activity a) throws Exception { ui(s, a::finish); until(() -> s.hasWindowFocus() && a.isDestroyed(), "the page again"); }
    static WindowInsets insets(View v) { return v.getRootWindowInsets(); }
    static boolean up(View v) { return insets(v).isVisible(IME) && insets(v).getInsets(IME).bottom > 0; }
    static int high(View v) { return insets(v).getInsets(IME).bottom; }
    static int bar(View v) { return insets(v).getInsets(BAR).bottom; }
    static Point screen(Activity a) { Point p = new Point(); a.getWindowManager().getDefaultDisplay().getRealSize(p); return p; }
    static int top(View v) { int[] p = new int[2]; v.getLocationOnScreen(p); return p[1]; }
    static int end(View v) { return top(v) + v.getHeight(); }
    static void tap(Instrumentation in, float x, float y) { long t = SystemClock.uptimeMillis(); finger(in, 0, x, y, t); finger(in, 1, x, y, t); }
    static void tap(Instrumentation in, View v) { int[] p = new int[2]; v.getLocationOnScreen(p); tap(in, p[0] + v.getWidth() / 2f, p[1] + v.getHeight() / 2f); }
    /** A key in this row of four, so many tenths of the width from the left */
    static void key(Instrumentation in, Activity f, int row, float x) { Point p = screen(f); int bar = bar(last), h = high(last) - bar; tap(in, p.x * x / 10, p.y - bar - h + h * (row + 0.5f) / 4); }
    /** The same key for as long as it takes for its others to come, then so many of these to the right */
    static void hold(Instrumentation in, Activity f, int row, float x, int right) throws Exception { Point p = screen(f); int bar = bar(last), h = high(last) - bar; float y = p.y - bar - h + h * (row + 0.5f) / 4; long t = SystemClock.uptimeMillis(); finger(in, 0, p.x * x / 10, y, t); Thread.sleep(ViewConfiguration.getKeyRepeatTimeout() + 300); if (right != 0) finger(in, 2, p.x * (x + right) / 10, y, t); finger(in, 1, p.x * (x + right) / 10, y, t); }
    static void written(EditText e, String s) throws Exception { try { until(() -> e.getText().toString().equals(s), "text"); } catch (AssertionError x) { eq(e.getText().toString(), s); } }

    static void all(Suite s) {
        Instrumentation in = new Instrumentation();
        s.test("a bar at the bottom", () -> {
            Activity f = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE); View d = f.getWindow().getDecorView(); Point p = screen(f), q = new Point(); int b = Math.round(16 * f.getResources().getDisplayMetrics().density);
            eq(bar(d), b); eq(insets(d).isVisible(BAR), true); eq(end(last), p.y - b);
            // what the app is told of the display and of its window says the same
            f.getWindowManager().getDefaultDisplay().getSize(q); eq(q.y, p.y - b); WindowMetrics m = f.getWindowManager().getCurrentWindowMetrics(); eq(m.getBounds().height(), p.y); eq(m.getWindowInsets().getInsets(BAR).bottom, b);
            eq(f.getResources().getDimensionPixelSize(f.getResources().getIdentifier("navigation_bar_height", "dimen", "android")), b); eq(f.getResources().getInteger(f.getResources().getIdentifier("config_navBarInteractionMode", "integer", "android")), 2);
            eq(android.provider.Settings.Secure.getInt(f.getContentResolver(), "navigation_mode"), 2);
            // an app can hide it, in the new way and in the old one, and the other one stays
            ui(s, () -> d.getWindowInsetsController().hide(BAR)); until(() -> !insets(d).isVisible(BAR) && end(last) == p.y, "no bar"); eq(insets(d).isVisible(WindowInsets.Type.statusBars()), true);
            ui(s, () -> d.getWindowInsetsController().show(BAR)); until(() -> insets(d).isVisible(BAR) && end(last) == p.y - b, "the bar again");
            ui(s, () -> d.setSystemUiVisibility(View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY)); until(() -> end(last) == p.y, "no bar, as it used to be asked for"); ui(s, () -> d.setSystemUiVisibility(0)); until(() -> end(last) == p.y - b, "the bar once more");
            over(s, f);
        });
        s.test("what lies behind the bar", () -> {
            // the library for first screens takes it away on Android 10 and 11 only, and the theme that comes after it says nothing of that: React Native looks here
            int[] what = { android.R.attr.enforceNavigationBarContrast }; android.content.res.Resources.Theme t = s.getResources().newTheme(), o = s.getResources().newTheme();
            t.applyStyle(R.style.First, true); t.applyStyle(R.style.Empty, true); eq(t.obtainStyledAttributes(what).getBoolean(0, true), true);
            // who says so for every Android means it
            o.applyStyle(R.style.Bare, true); eq(o.obtainStyledAttributes(what).getBoolean(0, true), false);
            ui(s, () -> { for (int i : new int[] { R.style.First, R.style.Bare }) { Window w = new android.app.Dialog(s, i).getWindow(); w.getDecorView(); eq(w.isNavigationBarContrastEnforced(), i == R.style.First); } });
        });
        s.test("the keyboard comes and goes", () -> {
            Activity f = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE); View d = f.getWindow().getDecorView(); Point p = screen(f); InputMethodManager m = f.getSystemService(InputMethodManager.class);
            eq(up(d), false); tap(in, last); until(() -> up(d), "the keyboard"); int h = high(d); eq(h > p.y / 5 && h <= p.y / 2, true);
            until(() -> end(last) == p.y - h, "a form above it"); eq(insets(d).getSystemWindowInsetBottom(), h); Rect r = new Rect(); ui(s, () -> d.getWindowVisibleDisplayFrame(r)); eq(r.bottom, p.y - h);
            // back is for the keyboard first
            in.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK); until(() -> !up(d) && end(last) == p.y - bar(d), "nothing over the form"); eq(f.isFinishing(), false);
            ui(s, () -> eq(m.showSoftInput(last, 0), true)); until(() -> up(d) && end(last) == p.y - h, "it is asked for"); ui(s, () -> m.hideSoftInputFromWindow(last.getWindowToken(), 0)); until(() -> !up(d) && end(last) == p.y - bar(d), "it is sent away");
            // another page does not have it, and the one below does not have it any more
            tap(in, last); until(() -> up(d), "the keyboard again"); Phonebook.Screen.now = null; ui(s, () -> f.startActivity(new Intent(f, Phonebook.Screen.class))); Phonebook.until(s, () -> Phonebook.Screen.now != null && Phonebook.Screen.now.hasWindowFocus());
            View o = Phonebook.Screen.now.getWindow().getDecorView(); until(() -> !up(o) && !o.isLayoutRequested(), "a page without it"); ui(s, () -> Phonebook.Screen.now.finish()); until(() -> f.hasWindowFocus() && !up(d), "the form without it");
            over(s, f);
        });
        s.test("a field that the keyboard would cover", () -> {
            Activity f = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_PAN); View d = f.getWindow().getDecorView(); Point p = screen(f); int was = top(name), at = top(last);
            tap(in, last); until(() -> up(d) && end(last) <= p.y - high(d), "all of it goes up"); eq(top(name) < was, true); eq(last.getHeight() > 0 && top(last) - top(name) == at - was, true);
            in.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK); until(() -> top(last) == at && top(name) == was, "and down again"); over(s, f);
            // one that wants to stay where it is does
            Activity g = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING); View e = g.getWindow().getDecorView(); tap(in, last); until(() -> up(e), "the keyboard"); Thread.sleep(400); eq(top(last), at); over(s, g);
        });
        s.test("a question above the keyboard", () -> {
            EditText[] t = { null }; AlertDialog[] a = { null }; Point p = screen(s);
            ui(s, () -> { t[0] = new EditText(s); a[0] = new AlertDialog.Builder(s).setTitle("Name").setView(t[0]).setPositiveButton("OK", null).show(); }); until(() -> t[0].hasWindowFocus() && t[0].isLaidOut(), "the question");
            View d = a[0].getWindow().getDecorView(); int was = top(d); tap(in, t[0]); until(() -> up(s.getWindow().getDecorView()), "the keyboard"); int h = high(s.getWindow().getDecorView()); until(() -> top(d) < was && end(d) <= p.y - h, "it makes room");
            ui(s, a[0]::dismiss); until(() -> s.hasWindowFocus() && !up(s.getWindow().getDecorView()), "both are gone");
        });
        s.test("what is typed on the keyboard", () -> {
            Activity f = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE); View d = f.getWindow().getDecorView();
            tap(in, name); until(() -> up(d), "the keyboard"); Thread.sleep(400);
            // qwertyuiop, asdfghjkl, shift zxcvbnm backspace, symbols comma space stop enter; each word begins with a capital, because the field says so
            key(in, f, 1, 1); written(name, "A"); key(in, f, 2, 7); written(name, "An"); key(in, f, 1, 1); written(name, "Ana"); key(in, f, 3, 5); written(name, "Ana "); Thread.sleep(100); key(in, f, 0, 4.5f); written(name, "Ana T");
            key(in, f, 2, 9.5f); written(name, "Ana "); key(in, f, 2, 9.5f); written(name, "Ana");
            // shift for one letter, twice for all
            key(in, f, 2, 0.5f); key(in, f, 0, 0.5f); key(in, f, 0, 0.5f); written(name, "AnaQq"); key(in, f, 2, 0.5f); key(in, f, 2, 0.5f); key(in, f, 0, 0.5f); key(in, f, 0, 0.5f); written(name, "AnaQqQQ"); key(in, f, 2, 0.5f);
            // signs, and back to letters
            key(in, f, 3, 0.5f); key(in, f, 0, 0.5f); key(in, f, 1, 0.5f); written(name, "AnaQqQQ1@"); key(in, f, 3, 0.5f); key(in, f, 0, 9.5f); written(name, "AnaQqQQ1@p");
            // one that is held down goes on
            Point p = screen(f); int b = bar(d), h = high(d) - b; float x = p.x * 0.95f, y = p.y - b - h + h * 2.5f / 4; long t = SystemClock.uptimeMillis(); finger(in, 0, x, y, t); until(() -> name.length() == 0, "all of it goes"); finger(in, 1, x, y, t);
            // a finger that has come down on a key and goes to another one means that
            t = SystemClock.uptimeMillis(); finger(in, 0, p.x * 0.05f, p.y - b - h + h / 8f, t); finger(in, 2, p.x * 0.15f, p.y - b - h + h / 8f, t); finger(in, 1, p.x * 0.15f, p.y - b - h + h / 8f, t); written(name, "W");
            // the next field wants a number, and the one after it none
            key(in, f, 3, 9.5f); until(() -> number.hasFocus(), "the next field"); eq(up(d), true); Thread.sleep(200);
            key(in, f, 1, 3.75f); key(in, f, 3, 6.25f); key(in, f, 2, 1.25f); written(number, "5.7"); key(in, f, 0, 8.75f); written(number, "5."); key(in, f, 3, 8.75f); until(() -> !up(d), "that was all");
            over(s, f);
        });
        s.test("letters with accents", () -> {
            Activity f = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE); View d = f.getWindow().getDecorView(); tap(in, name); until(() -> up(d), "the keyboard"); Thread.sleep(400);
            // a key that is held has others of its kind above it, and the first of them is right there; each word begins with a capital
            hold(in, f, 1, 1, 0); written(name, "\u00c1"); hold(in, f, 2, 7, 0); written(name, "\u00c1\u00f1"); hold(in, f, 1, 1, 1); written(name, "\u00c1\u00f1\u00e0");
            // those of the row at the top lie above the keyboard
            hold(in, f, 0, 8.5f, 0); hold(in, f, 0, 2.5f, 1); written(name, "\u00c1\u00f1\u00e0\u00f3\u00e8"); hold(in, f, 3, 8, 0); written(name, "\u00c1\u00f1\u00e0\u00f3\u00e8?");
            over(s, f);
        });
        s.test("the keyboard moves", () -> {
            Activity f = form(s, WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE); View d = f.getWindow().getDecorView(); List<String> l = Collections.synchronizedList(new ArrayList<>()); List<Integer> way = Collections.synchronizedList(new ArrayList<>());
            ui(s, () -> { f.getWindow().setDecorFitsSystemWindows(false); last.requestFocus(); d.setWindowInsetsAnimationCallback(new WindowInsetsAnimation.Callback(WindowInsetsAnimation.Callback.DISPATCH_MODE_STOP) {
                @Override public void onPrepare(WindowInsetsAnimation a) { if ((a.getTypeMask() & IME) != 0) l.add("prepare"); }
                @Override public WindowInsetsAnimation.Bounds onStart(WindowInsetsAnimation a, WindowInsetsAnimation.Bounds b) { if ((a.getTypeMask() & IME) != 0) { l.add("start"); way.clear(); } return b; }
                @Override public WindowInsets onProgress(WindowInsets i, List<WindowInsetsAnimation> a) { way.add(i.getInsets(IME).bottom); return i; }
                @Override public void onEnd(WindowInsetsAnimation a) { if ((a.getTypeMask() & IME) != 0) l.add("end"); }
            }); });
            until(() -> last.hasFocus(), "the field"); ui(s, () -> d.getWindowInsetsController().show(IME)); until(() -> l.contains("end"), "it is there"); eq(l.toString(), "[prepare, start, end]"); eq(up(d), true);
            List<Integer> w = new ArrayList<>(way), o = new ArrayList<>(w); Collections.sort(o); eq(w, o); eq(new HashSet<>(w).size() > 3, true); eq(w.get(w.size() - 1), high(d)); eq(w.get(0) < high(d), true);
            l.clear(); ui(s, () -> d.getWindowInsetsController().hide(IME)); until(() -> l.contains("end"), "it is gone"); eq(l.toString(), "[prepare, start, end]"); until(() -> !up(d), "nothing there"); w = new ArrayList<>(way); eq(new HashSet<>(w).size() > 3 && w.get(0) > w.get(w.size() - 1), true);
            // and it comes again when somebody touches the field that still has the focus
            l.clear(); tap(in, last); until(() -> l.contains("end") && up(d), "once more"); over(s, f);
        });
    }
}
