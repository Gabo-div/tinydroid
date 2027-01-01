package tinydroid;

import android.graphics.*;
import android.os.*;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import java.util.ArrayList;

/**
 * The keyboard on the screen: when it is there, and what becomes of its keys. How it looks and which key a finger means is core/src/fw/soft.rs. As on a phone the window that it writes into moves
 * it: that one has its surface in hand (InsetsSourceControl), lets it slide in and out, and says when it is to be seen.
 */
final class Soft {
    private static native void set(SurfaceControl s, int type, int options, int foot, boolean dark, boolean anew, boolean spanish);
    /** The field wants a capital now, or not. */
    private static native void auto(boolean capital);
    /** What a finger does, on its way over the keys. Returns letters, and key codes below 0. */
    private static native int[] touch(int action, int who, float x, float y);

    /** What a finger comes down on when it is this */
    static final Wm.Win KEYS = new Wm.Win();
    private static final int IME = WindowInsets.Type.ime();
    private static SurfaceControl sc;
    private static final Rect frame = new Rect();
    /** The window that has it in hand; was that one told to show it; does it */
    private static Wm.Win at; private static boolean on, seen;
    private static final Handler h = new Handler(Boot.looper);
    private static final Runnable go = Soft::go, again = Soft::again;

    static boolean seen() { return seen; }
    /** So much of the bottom of this window, or of any (null), is covered by it, or would be. */
    static int over(Wm.Win w) { return seen && !above(w) ? frame.height() : 0; }
    /** It lies right above everything that belongs to the window with the field. What has come later, such as a question without a field, lies above it. */
    private static int z() { Wm.Win w = at; while (w.parent != null) w = w.parent; return w.rank * 100 + 50; }
    private static boolean above(Wm.Win w) { return w != null && at != null && w.z() > z(); }
    static boolean hit(Wm.Win w, int x, int y) { return seen && !above(w) && frame.contains(x, y); }
    static boolean covers(Wm.Win w, Rect r) { return seen && !above(w) && Rect.intersects(frame, r); }
    static void insets(InsetsState s, Wm.Win w) {
        if (at == null) return;
        InsetsSource i = s.getSource(InsetsState.ITYPE_IME);
        i.setFrame(frame); i.setVisible(seen && !above(w));
    }
    /** (whoever gets one lets go of its surface some day) */
    static InsetsSourceControl control(Wm.Win w) { return w != at || w == null ? null : new InsetsSourceControl(InsetsState.ITYPE_IME, new SurfaceControl(sc, "keyboard"), new Point(frame.left, frame.top)); }

    /** Something has changed that matters for it: the field, what the app or somebody wants, the windows, the screen. */
    static void follow() { if (at == null && !Misc.Ime.wanted()) return; h.removeCallbacks(go); h.post(go); }
    private static void go() {
        Wm wm = Wm.get();
        Wm.Win w = wm.under != null && wm.under.shown() ? wm.under : null;
        if (at != null && at != w) leave(wm);
        boolean want = w != null && Misc.Ime.wanted();
        if (!want) { if (on) { on = false; try { at.client.hideInsets(IME, true); } catch (RemoteException e) { } } return; }
        int[] d = Sys.display();
        int foot = wm.bottom();
        DisplayCutout k = Boot.cut();
        Rect r = new Rect(k.getSafeInsetLeft(), d[1] - Math.min(256 * d[2] / 160 + foot, d[1] / 2), d[0] - k.getSafeInsetRight(), d[1]);
        boolean moved = !r.equals(frame), anew = !on;
        frame.set(r);
        if (sc == null) sc = new SurfaceControl.Builder(wm.ss).setName("keyboard").setBufferSize(r.width(), r.height()).build();
        if (at == null || moved) try (SurfaceControl.Transaction t = new SurfaceControl.Transaction()) { t.setBufferSize(sc, r.width(), r.height()).setPosition(sc, r.left, r.top).apply(); }
        EditorInfo e = Misc.Ime.ei;
        set(sc, e == null ? 0 : e.inputType, e == null ? 0 : e.imeOptions, foot, Boot.dark(), anew, Boot.locale().getLanguage().equals("es"));
        capitals();
        try {
            if (at == null || moved) { at = w; order(); at.client.insetsControlChanged(wm.insets(at), wm.controls(at)); if (seen) wm.changed(); }
            if (anew) { on = true; at.client.showInsets(IME, true); }
        } catch (RemoteException x) { }
    }
    private static void leave(Wm wm) {
        Wm.Win w = at;
        at = null; on = false;
        try (SurfaceControl.Transaction t = new SurfaceControl.Transaction()) { t.hide(sc).apply(); }
        see(false);
        if (wm.wins.contains(w)) try { w.client.insetsControlChanged(wm.insets(w), wm.controls(w)); } catch (RemoteException e) { }
    }
    static void order() { if (at != null) try (SurfaceControl.Transaction t = new SurfaceControl.Transaction()) { t.setLayer(sc, z()).apply(); } }
    private static void see(boolean yes) { if (seen == yes) return; seen = yes; if (!yes) touch(-2, 0, 0, 0); Wm.get().changed(); Wm.get().bars(); if (Wm.web != null) h.post(Wm.web); }
    /** The window with the field says what it shows. It can also do that by itself: with a WindowInsetsController, or when somebody pushes the keyboard away with a list. */
    static void heard(Wm.Win w, InsetsState s) {
        if (w != at) return;
        boolean yes = s.getSourceOrDefaultVisibility(InsetsState.ITYPE_IME);
        if (yes == seen) return;
        see(yes);
        if (yes != on) { on = yes; Misc.Ime.turned(yes); }
    }

    static void finger(int action, int who, float x, float y) {
        int[] v = touch(seen ? action : MotionEvent.ACTION_CANCEL, who, x - frame.left, y - frame.top);
        write(v);
        // the one that takes back goes on doing so as long as it is held, and others show what else they have
        if (action == MotionEvent.ACTION_DOWN) { h.removeCallbacks(again); h.postDelayed(again, ViewConfiguration.getKeyRepeatTimeout()); }
    }
    private static void again() { int[] v = touch(-1, 0, 0, 0); write(v); if (v.length > 0) h.postDelayed(again, ViewConfiguration.getKeyRepeatDelay()); }
    private static void write(int[] v) {
        for (int k : v) if (k > 0) Wm.type(new String(Character.toChars(k))); else if (k != -KeyEvent.KEYCODE_ENTER || !Misc.Ime.action()) Misc.Ime.press(-k);
        // (a key is on its way to the field only after this)
        if (v.length > 0) h.post(Soft::capitals);
    }
    /** Which letters are to be large, it says itself: it knows what stands before them. */
    private static void capitals() {
        EditorInfo e = Misc.Ime.ei;
        int which = e == null || (e.inputType & EditorInfo.TYPE_MASK_CLASS) != EditorInfo.TYPE_CLASS_TEXT ? 0 : e.inputType & (EditorInfo.TYPE_TEXT_FLAG_CAP_CHARACTERS | EditorInfo.TYPE_TEXT_FLAG_CAP_WORDS | EditorInfo.TYPE_TEXT_FLAG_CAP_SENTENCES);
        if (which == 0 || Misc.Ime.ic == null) { auto(false); return; }
        try { Misc.Ime.ic.getCursorCapsMode(which, Sys.implement(Said.class)); } catch (RemoteException x) { }
    }
    abstract static class Said extends com.android.internal.inputmethod.IIntResultCallback.Stub { public void onResult(int mode) { if (h.getLooper().isCurrentThread()) auto(mode != 0); else h.post(() -> auto(mode != 0)); } }
}
