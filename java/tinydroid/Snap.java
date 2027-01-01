package tinydroid;

import android.app.Activity;
import android.content.*;
import android.graphics.*;
import android.net.Uri;
import android.os.Bundle;
import android.provider.MediaStore;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.text.SimpleDateFormat;
import java.util.*;

import static tinydroid.Sys.tr;

/**
 * The camera app, for apps that leave a photo to another one (MediaStore.ACTION_IMAGE_CAPTURE). Nothing is in front of it: the photo is a picture of ours with the time in it, so that no two
 * are the same, or one that somebody has chosen.
 */
public final class Snap extends Activity {
    static final String PAGE = "tinydroid.Snap";
    /** What was chosen, for all apps. It is a copy: the original may go. */
    private static final File OWN = new File("/data/system/camera.jpg");
    private static final int LONG = 1600, SHORT = 1200, SMALL = 240;
    /** The chosen picture as large as it is needed here, the right way up; null: ours */
    private Bitmap pic;
    private View view, ours;

    /** On a phone an app that names the permission in its manifest has to have it here, too; one that does not name it needs none. */
    static void check(Intent i) {
        android.content.pm.PackageParser.Package p = Pm.get().app;
        String n = android.Manifest.permission.CAMERA;
        if (MediaStore.ACTION_IMAGE_CAPTURE.equals(i.getAction()) && p.requestedPermissions.contains(n) && Pm.get().perm(n, p.packageName) != 0) throw new SecurityException("Permission Denial: starting " + i + " from " + p.packageName + " with revoked permission " + n);
    }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setResult(RESULT_CANCELED);
        float d = getResources().getDisplayMetrics().density;
        LinearLayout root = new LinearLayout(this), more = new LinearLayout(this), foot = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL); root.setBackgroundColor(0xff101010); root.setFitsSystemWindows(true);
        getWindow().setStatusBarColor(0xff101010); getWindow().setNavigationBarColor(0xff101010);
        view = new View(this) {
            @Override protected void onDraw(Canvas c) {
                float w = pic == null ? wide() : pic.getWidth(), h = pic == null ? LONG + SHORT - wide() : pic.getHeight(), k = Math.min(getWidth() / w, getHeight() / h);
                c.translate((getWidth() - w * k) / 2, (getHeight() - h * k) / 2); c.scale(k, k);
                if (pic == null) scene(c, w, h); else c.drawBitmap(pic, 0, 0, new Paint(Paint.FILTER_BITMAP_FLAG));
            }
        };
        root.addView(view, new LinearLayout.LayoutParams(-1, 0, 1));
        int e = (int) (8 * d);
        more.setPadding(e, e, e, 0); foot.setPadding(e, 0, 2 * e, e);
        more.addView(button(tr("Choose a picture"), () -> startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*").setComponent(new ComponentName("android", "tinydroid.Pick")), 1)));
        more.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1));
        more.addView(ours = button(tr("Test picture"), () -> { OWN.delete(); show(null); }));
        foot.addView(button(tr("Cancel"), this::finish));
        foot.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1));
        Button take = new Button(this);
        take.setText(tr("Take photo")); take.setTextColor(-1); take.setBackgroundTintList(android.content.res.ColorStateList.valueOf(Browse.BLUE)); take.setOnClickListener(v -> take());
        foot.addView(take);
        root.addView(more, new LinearLayout.LayoutParams(-1, -2)); root.addView(foot, new LinearLayout.LayoutParams(-1, -2));
        setContentView(root);
        Bitmap own = null;
        if (OWN.exists()) try { own = read(OWN); } catch (IOException x) { android.util.Log.w("tinydroid", "camera", x); }
        show(own);
    }
    private Button button(String s, Runnable r) { Button x = new Button(this, null, android.R.attr.borderlessButtonStyle); x.setText(s); x.setTextColor(0xff8ab4f8); x.setOnClickListener(v -> r.run()); return x; }
    private void show(Bitmap b) { pic = b; ours.setVisibility(b == null ? View.GONE : View.VISIBLE); view.invalidate(); }
    /** The photo is held as the device is. */
    private int wide() { return view.getWidth() > view.getHeight() ? LONG : SHORT; }
    private static void scene(Canvas c, float w, float h) {
        float u = Math.min(w, h);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setShader(new LinearGradient(0, 0, 0, h * .7f, 0xff4a8fe0, 0xfffbe3cc, Shader.TileMode.CLAMP)); c.drawRect(0, 0, w, h, p); p.setShader(null);
        c.save(); c.clipRect(0, 0, w, h);
        p.setColor(0xfffff3c4); c.drawCircle(w * .72f, h * .24f, u * .09f, p);
        p.setColor(0xff6f9a7c); c.drawCircle(w * .2f, h * .62f + u, u, p);
        p.setColor(0xff3f6b54); c.drawCircle(w * .85f, h * .74f + u * 1.1f, u * 1.1f, p);
        c.restore();
        p.setColor(-1); p.setTextSize(u * .07f); c.drawText(tr("Test picture"), u * .06f, h - u * .13f, p);
        p.setTextSize(u * .045f); c.drawText(new SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS", Locale.ROOT).format(new Date()), u * .06f, h - u * .06f, p);
    }
    private Bitmap photo() { int w = wide(), h = LONG + SHORT - w; Bitmap b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888); scene(new Canvas(b), w, h); return b; }

    private void take() {
        Uri to = getIntent().getParcelableExtra(MediaStore.EXTRA_OUTPUT);
        Intent back = null;
        if (to == null) {
            Bitmap b = pic == null ? photo() : pic;
            float k = Math.min(1f, (float) SMALL / Math.max(b.getWidth(), b.getHeight()));
            back = new Intent().putExtra("data", Bitmap.createScaledBitmap(b, Math.max(1, Math.round(b.getWidth() * k)), Math.max(1, Math.round(b.getHeight() * k)), true));
        } else try (OutputStream o = getContentResolver().openOutputStream(to, "wt")) {
            if (pic == null) photo().compress(Bitmap.CompressFormat.JPEG, 90, o); else try (InputStream i = new FileInputStream(OWN)) { Store.copy(i, o); }
        } catch (IOException | RuntimeException e) { android.util.Log.w("tinydroid", "camera", e); Store.toast(tr("The picture can't be saved")); finish(); return; }
        setResult(RESULT_OK, back);
        finish();
    }

    @Override protected void onActivityResult(int req, int code, Intent i) {
        if (code != RESULT_OK || i == null || i.getData() == null) return;
        File f = new File(OWN.getPath() + ".new");
        try {
            BitmapFactory.Options o = new BitmapFactory.Options(); o.inJustDecodeBounds = true;
            try (InputStream s = getContentResolver().openInputStream(i.getData())) { BitmapFactory.decodeStream(s, null, o); }
            try (InputStream s = getContentResolver().openInputStream(i.getData()); OutputStream t = new FileOutputStream(f)) {
                // (a photo stays as it is, with its notes: an app may look which way is up)
                if ("image/jpeg".equals(o.outMimeType)) Store.copy(s, t);
                else { Bitmap b = BitmapFactory.decodeStream(s); if (b == null) throw new IOException("not a picture: " + i.getData()); b.compress(Bitmap.CompressFormat.JPEG, 95, t); }
            }
            Bitmap b = read(f);
            if (!f.renameTo(OWN)) throw new IOException("rename " + f);
            show(b);
        } catch (IOException | RuntimeException e) { f.delete(); android.util.Log.w("tinydroid", "camera", e); Store.toast(tr("This picture can't be opened")); }
    }
    private static Bitmap read(File f) throws IOException { return ImageDecoder.decodeBitmap(ImageDecoder.createSource(f), (d, i, s) -> { d.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE); d.setTargetSampleSize(Math.max(1, Math.max(i.getSize().getWidth(), i.getSize().getHeight()) / LONG)); }); }
}
