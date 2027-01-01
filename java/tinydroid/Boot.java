package tinydroid;

import android.app.ActivityThread;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.graphics.Rect;
import android.os.Looper;
import android.telephony.TelephonyFrameworkInitializer;
import android.util.DisplayMetrics;
import android.view.DisplayCutout;
import android.view.Surface;
import java.util.Locale;

import static tinydroid.Sys.tr;

/** Takes the place of init, zygote and system_server. */
public final class Boot {
    static ActivityThread thread;
    /** The main thread of the app. Whoever calls a service of the system may belong to another process (Realm), for which Looper.getMainLooper answers. */
    static Looper looper;
    /** The APK that runs, and what it was asked to do. */
    static String file, intent = "";

    /** @param arg path of the APK to run and maybe an intent for it, or "" for the home screen */
    public static void main(String arg) throws Throwable {
        android.os.Environment.initForCurrentUser();
        dalvik.system.RuntimeHooks.setTimeZoneIdSupplier(() -> android.os.SystemProperties.get("persist.sys.timezone"));
        ActivityThread.initializeMainlineModules();
        // which endings belong to which types: the table is made when somebody asks
        libcore.content.type.MimeMap.setDefaultSupplier(android.content.type.DefaultMimeMapFactory::create);
        Looper.prepareMainLooper();
        looper = Looper.getMainLooper();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            // as on a phone, the app ends even if nobody can say why: there may be no memory left for that, or an exception cannot be printed
            try {
                // like RuntimeInit.LoggingHandler, but with what Log.getStackTraceString leaves out (UnknownHostException)
                java.io.StringWriter all = new java.io.StringWriter();
                e.printStackTrace(new java.io.PrintWriter(all, true));
                android.util.Log.e("AndroidRuntime", "FATAL EXCEPTION: " + t.getName() + "\n" + all);
            } catch (Throwable x) { }
            try { Am.fell(e.getClass().getName()); } catch (Throwable x) { }
            if (Atm.get().returning) try {
                android.util.Log.w("tinydroid", "it fell while it was brought back, so it opens anew");
                Atm.get().crashed = true; // nothing is kept of this
                Sys.host("open " + file);
                return;
            } finally { Runtime.getRuntime().halt(10); }
            try {
                Throwable c = e;
                for (int i = 0; i < 100 && c.getCause() != null && c.getCause() != c; i++) c = c.getCause();
                Sys.thrown(c);
                Probe.crashed(c.toString());
                Sys.host("crash " + c + (c.getStackTrace().length > 0 ? " at " + c.getStackTrace()[0] : ""));
            } catch (Throwable x) { Sys.thrown(e); Sys.host("crash " + e.getClass().getName()); } finally { Runtime.getRuntime().halt(10); }
        });
        // (the name of a file may have spaces)
        int sp = arg.indexOf(" intent:");
        if (sp > 0) { intent = arg.substring(sp + 1); arg = arg.substring(0, sp); }
        file = arg.isEmpty() ? "/system/app/home.apk" : arg;
        // an archive is unpacked while the home screen is there, then the app opens
        if (Bundles.named(file)) { Bundles.wanted = file; file = "/system/app/home.apk"; intent = ""; }
        String why = Apps.arrive(file);
        if (why != null) { Sys.host("toast 6000 " + why); file = "/system/app/home.apk"; intent = ""; }
        Apps.lent();
        Prefs.start();
        String gone = open();
        // (somebody may have asked for it before there was an app to have settings for)
        turned();
        if (gone != null) { Sys.host("toast 9000 " + gone); intent = ""; }
        Prefs.begin();
        // as RuntimeInit does: the libraries behave for an app as in the version of Android that it was made for
        dalvik.system.VMRuntime.getRuntime().setTargetSdkVersion(Pm.get().app.applicationInfo.targetSdkVersion);
        Am.get();
        if (chosen("global", "wifi_on") != null) Radio.follow();
        Wm.get().bars();
        attach(0);
        Sync.begin();
        Looper.loop();
    }
    /** What ActivityThread.main does. `n`: in which process, 0 for the app itself (Realm) */
    static void attach(int n) throws Exception {
        java.lang.reflect.Constructor<ActivityThread> k = ActivityThread.class.getDeclaredConstructor();
        k.setAccessible(true);
        ActivityThread t = k.newInstance();
        if (n == 0) thread = t;
        java.lang.reflect.Method m = ActivityThread.class.getDeclaredMethod("attach", boolean.class, long.class);
        m.setAccessible(true);
        m.invoke(t, false, (long) n);
        // others post to the main thread through this
        java.lang.reflect.Method g = ActivityThread.class.getDeclaredMethod("getHandler");
        g.setAccessible(true);
        java.lang.reflect.Field f = ActivityThread.class.getDeclaredField("sMainThreadHandler");
        f.setAccessible(true);
        f.set(null, g.invoke(t));
    }

    /** Pages and services of other packages (ours, "android") run in the process of the app. Their Application is made here, before LoadedApk.makeApplication would do it: that also takes
     * their rules for the network for those of the process. If the app has rules for some domains it ended there, and otherwise it was left without its own: which certificates it trusts, and its pins. */
    static void beside(android.content.pm.ApplicationInfo i) {
        if (i.packageName.equals(Pm.get().app.packageName)) return;
        try {
            Object k = thread.getPackageInfoNoCheck(i, Am.compat());
            java.lang.reflect.Field f = k.getClass().getDeclaredField("mApplication");
            f.setAccessible(true);
            if (f.get(k) != null) return;
            Class<?> x = Class.forName("android.app.ContextImpl");
            java.lang.reflect.Method m = x.getDeclaredMethod("createAppContext", ActivityThread.class, k.getClass()), o = x.getDeclaredMethod("setOuterContext", android.content.Context.class);
            m.setAccessible(true); o.setAccessible(true);
            android.content.Context c = (android.content.Context) m.invoke(null, thread, k);
            android.app.Application a = android.app.Instrumentation.newApplication(android.app.Application.class, c);
            o.invoke(c, a);
            // (this list also keeps `k`, which the thread itself holds only weakly)
            java.lang.reflect.Field l = ActivityThread.class.getDeclaredField("mAllApplications");
            l.setAccessible(true);
            ((java.util.ArrayList<android.app.Application>) l.get(thread)).add(a);
            f.set(k, a);
        } catch (Exception e) { android.util.Log.w("tinydroid", "a page of " + i.packageName, e); }
    }

    /** Opens the app, or the home screen if that is not possible: then it says why. */
    private static String open() throws Exception {
        if (!new java.io.File(Bundles.base(file)).exists()) file = Apps.now(file);
        String name = file.substring(file.lastIndexOf('/') + 1), why;
        if (file.startsWith("/system/")) { Pm.get().install(file); return null; }
        if (!new java.io.File(Bundles.base(file)).exists()) { android.util.Log.e("tinydroid", "is not there any more: " + file); why = tr("{0} is no longer in the storage folder. Install the app again.", name); }
        else try { Pm.get().install(file); return null; } catch (Exception e) { android.util.Log.e("tinydroid", "cannot be opened: " + file, e); why = tr("{0} can't be opened because the file is damaged. Install the app again.", name); }
        android.util.Log.e("tinydroid", "in /data/app: " + java.util.Arrays.toString(new java.io.File("/data/app").list()));
        Apps.lost(file);
        file = "/system/app/home.apk";
        Pm.get().install(file);
        return why;
    }

    private static Configuration cfg;
    private static int seq;
    /** The languages of the device. This is one process, so `Locale.getDefault` is what the app has chosen for itself from some moment on: taken from there, the device seemed to speak another
     *  language as soon as it was turned, and activities that do not deal with that were made anew, which ends a game. */
    private static android.os.LocaleList locales = android.os.LocaleList.forLanguageTags(android.os.SystemProperties.get("tinydroid.locales"));
    static Locale locale() { return locales.get(0); }
    /** The device speaks another language from now on. `tags`: languages, the best one first, with commas between them */
    static void speaks(String tags) {
        android.os.LocaleList l = android.os.LocaleList.forLanguageTags(Sys.spoken(tags));
        if (l.equals(locales)) return;
        locales = l;
        android.os.SystemProperties.set("persist.sys.locale", l.get(0).toLanguageTag());
        android.os.SystemProperties.set("tinydroid.locales", l.toLanguageTags());
        Settings.get().put("system", "system_locales", l.toLanguageTags());
        Sys.host("language " + l.toLanguageTags());
        Atm.get().follow(true);
        clock();
        Am.get().news(new android.content.Intent(android.content.Intent.ACTION_LOCALE_CHANGED));
    }
    /** And stands in another time zone. */
    static void stands(String zone) {
        if (zone.equals(android.os.SystemProperties.get("persist.sys.timezone"))) return;
        android.os.SystemProperties.set("persist.sys.timezone", zone);
        try { if (Am.get().app != null) Am.get().app.updateTimeZone(); } catch (android.os.RemoteException e) { }
        clock();
        Am.get().news(new android.content.Intent(android.content.Intent.ACTION_TIMEZONE_CHANGED).putExtra("time-zone", zone).putExtra("android.intent.extra.TIMEZONE", zone));
    }
    /** "12", "24" or null. As long as nobody has changed a setting the table of them can wait until the app asks for one. */
    static String hours() {
        if (new java.io.File("/data/system/settings").exists()) return Settings.get().get("system", "time_12_24");
        String h = android.os.SystemProperties.get("tinydroid.hours");
        return h.isEmpty() ? null : h;
    }
    /** Hours up to 12 or up to 24: what was chosen, or else what the language has. Returns 0 and 1 for that and 2 for nothing chosen, as Android does. */
    static int clock() { String s = hours(); int n = "24".equals(s) ? 24 : "12".equals(s) ? 12 : 0; Sys.hours(n, config().getLayoutDirection() == android.view.View.LAYOUT_DIRECTION_RTL); return n == 24 ? 1 : n == 12 ? 0 : 2; }
    static void counts() {
        int n = clock();
        try { if (Am.get().app != null) Am.get().app.updateTimePrefs(n); } catch (android.os.RemoteException e) { }
        Am.get().news(new android.content.Intent(android.content.Intent.ACTION_TIME_CHANGED).putExtra("android.intent.extra.TIME_PREF_24_HOUR_FORMAT", n));
    }
    /** The device is held another way: the next one who asks gets a new one. */
    static void turned() { cfg = null; }
    /** Was it started as a television (--tv)? Then apps see one: a remote control instead of fingers, and their own pages for it. */
    static boolean tv() { return "1".equals(android.os.SystemProperties.get("tinydroid.tv")); }
    /** What somebody has changed in the settings of the device (see `hours`) */
    private static String chosen(String table, String k) { return Pm.get().app != null && new java.io.File("/data/system/settings").exists() ? Settings.get().get(table, k) : null; }
    static boolean dark() { return Integer.toString(android.app.UiModeManager.MODE_NIGHT_YES).equals(chosen("secure", "ui_night_mode")); }
    /** How large letters are: 1 is as they were made. Whatever is no size, or none that anybody can read, is that. */
    private static float letters() {
        String s = chosen("system", "font_scale");
        try { float f = s == null ? 1 : Float.parseFloat(s); return f >= 0.25f && f <= 5 ? f : 1; } catch (NumberFormatException e) { return 1; }
    }
    /** Does a keyboard come onto the screen, though the computer has one? (The setting that a phone has for one with keys) */
    static boolean board() { return !tv() && !"0".equals(chosen("secure", "show_ime_with_hard_keyboard")); }
    private static int foot, way, bar;
    private static DisplayCutout cut = DisplayCutout.NO_CUTOUT;
    /** How one gets around, by Android's numbers for it: 2 with swipes, 0 with buttons in the bar at the bottom. Below 0 there is no such bar, only what the window of the computer has. */
    static int way() { config(); return way; }
    /** How high that bar is */
    static int foot() { config(); return foot; }
    /** And the status bar: at least 24 dp, and nothing that is cut out of the screen there reaches further down. */
    static int bar() { config(); return bar; }
    /** What is cut out of the screen: nothing as it comes, or what a phone has there for its camera (the setting display_cutout) */
    static DisplayCutout cut() { config(); return cut; }
    /** It is in the middle of the upper edge of a phone that stands, so it is at a side when that one lies. Phones do not turn so far that it would be below. */
    private static DisplayCutout cut(boolean hole, int w, int h, int dpi, int turn) {
        int far = ((hole ? 40 : 48) * dpi + 80) / 160, half = ((hole ? 16 : 48) * dpi + 80) / 160;
        switch (turn) {
            case Surface.ROTATION_0: return new DisplayCutout(Insets.of(0, far, 0, 0), null, new Rect(w / 2 - half, 0, w / 2 + half, far), null, null);
            case Surface.ROTATION_90: return new DisplayCutout(Insets.of(far, 0, 0, 0), new Rect(0, h / 2 - half, far, h / 2 + half), null, null, null);
            case Surface.ROTATION_270: return new DisplayCutout(Insets.of(0, 0, far, 0), null, null, new Rect(w - far, h / 2 - half, w, h / 2 + half), null);
            default: return DisplayCutout.NO_CUTOUT;
        }
    }
    static Configuration config() {
        if (cfg != null) return cfg;
        int[] d = Sys.display();
        Configuration c = new Configuration();
        c.setToDefaults();
        c.fontScale = letters();
        String n = chosen("secure", "navigation_mode");
        way = tv() || n != null && n.startsWith("-") ? -1 : "0".equals(n) ? 0 : 2;
        foot = way < 0 ? 0 : ((way == 0 ? 48 : 16) * d[2] + 80) / 160;
        Sys.host("way " + way);
        String k = tv() ? null : chosen("secure", "display_cutout");
        boolean hole = "hole".equals(k);
        cut = hole || "notch".equals(k) ? cut(hole, d[0], d[1], d[2], d[4]) : DisplayCutout.NO_CUTOUT;
        bar = Math.max(24 * d[2] / 160, cut.getSafeInsetTop());
        Rect r = cut.isBoundsEmpty() ? null : cut.getBoundingRects().get(0), safe = cut.getSafeInsets();
        Sys.host("cut " + (r == null ? "" : r.left + " " + r.top + " " + r.right + " " + r.bottom + (hole ? " 1" : " 0")));
        c.densityDpi = d[2];
        c.screenWidthDp = c.compatScreenWidthDp = (d[0] - safe.left - safe.right) * 160 / d[2];
        c.screenHeightDp = c.compatScreenHeightDp = (d[1] - bar - foot) * 160 / d[2];
        c.smallestScreenWidthDp = c.compatSmallestScreenWidthDp = Math.min(d[0], d[1]) * 160 / d[2];
        c.orientation = d[0] <= d[1] ? Configuration.ORIENTATION_PORTRAIT : Configuration.ORIENTATION_LANDSCAPE;
        c.screenLayout = Configuration.reduceScreenLayout(Configuration.resetScreenLayout(0), Math.max(d[0], d[1]) * 160 / d[2], Math.min(d[0], d[1]) * 160 / d[2]);
        c.screenLayout = c.screenLayout & ~(Configuration.SCREENLAYOUT_LAYOUTDIR_MASK | Configuration.SCREENLAYOUT_ROUND_MASK) | Configuration.SCREENLAYOUT_LAYOUTDIR_LTR | Configuration.SCREENLAYOUT_ROUND_NO;
        c.colorMode = Configuration.COLOR_MODE_HDR_NO | Configuration.COLOR_MODE_WIDE_COLOR_GAMUT_NO;
        c.touchscreen = tv() ? Configuration.TOUCHSCREEN_NOTOUCH : Configuration.TOUCHSCREEN_FINGER;
        c.keyboard = Configuration.KEYBOARD_NOKEYS;
        c.keyboardHidden = Configuration.KEYBOARDHIDDEN_NO;
        c.hardKeyboardHidden = Configuration.HARDKEYBOARDHIDDEN_YES;
        c.navigation = tv() ? Configuration.NAVIGATION_DPAD : Configuration.NAVIGATION_NONAV;
        if (tv()) c.navigationHidden = Configuration.NAVIGATIONHIDDEN_NO;
        c.uiMode = (tv() ? Configuration.UI_MODE_TYPE_TELEVISION : Configuration.UI_MODE_TYPE_NORMAL) | (dark() ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO);
        c.setLocales(locales);
        c.windowConfiguration.setBounds(new Rect(0, 0, d[0], d[1]));
        c.windowConfiguration.setAppBounds(new Rect(safe.left, safe.top, d[0] - safe.right, d[1] - foot));
        c.windowConfiguration.setWindowingMode(1);
        c.windowConfiguration.setActivityType(1);
        c.windowConfiguration.setRotation(d[4]);
        c.seq = ++seq;
        return cfg = c;
    }
}
