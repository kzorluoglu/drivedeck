package com.android.systemui.drivedeck;

import android.app.Activity;
import android.app.ActivityOptions;
import android.app.ActivityTaskManager;
import android.app.PendingIntent;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.res.ColorStateList;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Bundle;
import android.os.RemoteException;
import android.view.Gravity;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextClock;
import android.widget.TextView;

import com.android.systemui.R;
import com.android.systemui.SystemUIApplication;
import com.android.wm.shell.TaskView;
import com.android.wm.shell.TaskViewFactory;

import java.text.Collator;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Optional;

/** The DriveDeck dashboard, hosted by the system UI process. */
public final class DriveDeckDashboardActivity extends Activity {
    private static final int BACKGROUND = 0xff0b1118;
    private static final int PANEL = 0xff182432;
    private static final int SURFACE = 0xff24364a;
    private static final int TEXT = 0xffe8f1fb;
    private static final int MUTED = 0xffa9bbcd;
    private static final int MATCH_PARENT = ViewGroup.LayoutParams.MATCH_PARENT;
    private static final int WRAP_CONTENT = ViewGroup.LayoutParams.WRAP_CONTENT;

    private FrameLayout mOverlay;
    private FrameLayout mPanel;
    private TextView mOverlayTitle;
    private TaskView mTaskView;
    private PendingIntent mPendingLaunch;
    private int mTaskId = -1;
    private int mRequest;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(createDashboard());
        WindowInsetsController insets = getWindow().getInsetsController();
        if (insets != null) {
            insets.setSystemBarsBehavior(
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            insets.hide(WindowInsets.Type.systemBars());
        }
    }

    private LinearLayout createDashboard() {
        LinearLayout dashboard = column();
        dashboard.setBackgroundColor(BACKGROUND);
        dashboard.setPadding(dp(14), dp(12), dp(14), dp(10));

        FrameLayout stage = new FrameLayout(this);
        dashboard.addView(stage, new LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f));
        LinearLayout body = new LinearLayout(this);
        stage.addView(body, new FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT));
        LinearLayout vehicle = column();
        vehicle.setPadding(dp(16), dp(14), dp(16), dp(12));
        vehicle.setBackground(panel(PANEL));
        LinearLayout.LayoutParams vehicleParams = new LinearLayout.LayoutParams(0, MATCH_PARENT, 1f);
        vehicleParams.setMarginEnd(dp(12));
        body.addView(vehicle, vehicleParams);

        TextView vehicleLabel = text(getString(R.string.drivedeck_vehicle), 20, TEXT);
        vehicleLabel.setTypeface(null, Typeface.BOLD);
        vehicle.addView(vehicleLabel);
        ImageView illustration = new ImageView(this);
        illustration.setImageResource(R.drawable.drivedeck_vehicle);
        illustration.setScaleType(ImageView.ScaleType.FIT_CENTER);
        illustration.setImportantForAccessibility(ImageView.IMPORTANT_FOR_ACCESSIBILITY_NO);
        vehicle.addView(illustration, new LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f));

        FrameLayout home = new FrameLayout(this);
        home.setBackground(panel(PANEL));
        body.addView(home, new LinearLayout.LayoutParams(0, MATCH_PARENT, 2.4f));
        Button openApps = button(getText(R.string.drivedeck_open_apps));
        openApps.setPadding(dp(24), 0, dp(24), 0);
        home.addView(openApps, new FrameLayout.LayoutParams(WRAP_CONTENT, dp(52), Gravity.CENTER));
        openApps.setOnClickListener(view -> showAppList());
        addOverlay(stage);

        LinearLayout dock = new LinearLayout(this);
        dock.setGravity(Gravity.CENTER_VERTICAL);
        dock.setPadding(dp(10), 0, dp(10), 0);
        dock.setBackground(panel(PANEL));
        LinearLayout.LayoutParams dockParams = new LinearLayout.LayoutParams(MATCH_PARENT, dp(54));
        dockParams.topMargin = dp(10);
        dashboard.addView(dock, dockParams);
        addDockButton(dock, R.string.drivedeck_home, this::closeOverlay);
        addDockButton(dock, R.string.drivedeck_apps, this::showAppList);
        TextClock clock = new TextClock(this);
        clock.setFormat12Hour("HH:mm");
        clock.setFormat24Hour("HH:mm");
        clock.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        clock.setPadding(0, 0, dp(12), 0);
        clock.setTextColor(TEXT);
        clock.setTextSize(19);
        dock.addView(clock, new LinearLayout.LayoutParams(0, MATCH_PARENT, 1f));
        return dashboard;
    }

    private void addOverlay(FrameLayout stage) {
        mOverlay = new FrameLayout(this);
        mOverlay.setBackgroundColor(0xB0050910);
        mOverlay.setOnClickListener(view -> closeOverlay());
        stage.addView(mOverlay, new FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT));

        LinearLayout window = column();
        window.setBackground(panel(PANEL));
        window.setClipToOutline(true);
        window.setClickable(true);
        FrameLayout.LayoutParams windowParams = new FrameLayout.LayoutParams(
                MATCH_PARENT, MATCH_PARENT, Gravity.CENTER);
        int margin = Math.max(dp(24), getResources().getDisplayMetrics().widthPixels / 6);
        windowParams.setMargins(margin, dp(18), margin, dp(18));
        mOverlay.addView(window, windowParams);

        LinearLayout header = new LinearLayout(this);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp(16), 0, dp(8), 0);
        window.addView(header, new LinearLayout.LayoutParams(MATCH_PARENT, dp(54)));
        mOverlayTitle = text("", 18, TEXT);
        mOverlayTitle.setTypeface(null, Typeface.BOLD);
        header.addView(mOverlayTitle, new LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f));
        Button close = button(getText(R.string.drivedeck_close));
        header.addView(close, new LinearLayout.LayoutParams(dp(84), dp(44)));
        close.setOnClickListener(view -> closeOverlay());

        mPanel = new FrameLayout(this);
        window.addView(mPanel, new LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f));
        mOverlay.setVisibility(FrameLayout.GONE);
    }

    private void showOverlay(CharSequence title) {
        clearPanel();
        mOverlayTitle.setText(title);
        mOverlay.setVisibility(FrameLayout.VISIBLE);
    }

    private void closeOverlay() {
        clearPanel();
        mOverlay.setVisibility(FrameLayout.GONE);
    }

    private void showAppList() {
        showOverlay(getText(R.string.drivedeck_apps));
        Intent launcher = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        Collator collator = Collator.getInstance();
        Map<String, ResolveInfo> apps = new LinkedHashMap<>();
        getPackageManager().queryIntentActivities(launcher, 0).stream()
                .filter(info -> !getPackageName().equals(info.activityInfo.packageName))
                .sorted((left, right) -> collator.compare(left.loadLabel(getPackageManager()).toString(),
                        right.loadLabel(getPackageManager()).toString()))
                .forEach(info -> apps.putIfAbsent(info.activityInfo.packageName, info));

        if (apps.isEmpty()) {
            showMessage(R.string.drivedeck_no_apps);
            return;
        }
        ScrollView scroll = new ScrollView(this);
        LinearLayout items = column();
        items.setPadding(dp(18), dp(16), dp(18), dp(16));
        scroll.addView(items, new ScrollView.LayoutParams(MATCH_PARENT, WRAP_CONTENT));
        mPanel.addView(scroll, new FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT));
        for (ResolveInfo app : apps.values()) {
            Button row = button(app.loadLabel(getPackageManager()));
            row.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
            row.setPaddingRelative(dp(16), 0, dp(16), 0);
            LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(MATCH_PARENT, dp(50));
            params.bottomMargin = dp(8);
            items.addView(row, params);
            row.setOnClickListener(view -> openInPanel(app.activityInfo));
        }
    }

    private void openInPanel(ActivityInfo app) {
        if (!ActivityInfo.isResizeableMode(app.resizeMode)) {
            showMessage(R.string.drivedeck_app_incompatible);
            return;
        }
        Optional<TaskViewFactory> factory =
                ((SystemUIApplication) getApplication()).getDriveDeckTaskViewFactory();
        if (!factory.isPresent()) {
            showMessage(R.string.drivedeck_panel_unavailable);
            return;
        }
        showOverlay(app.loadLabel(getPackageManager()));
        final int request = mRequest;
        Intent intent = Intent.makeMainActivity(new ComponentName(app.packageName, app.name))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_MULTIPLE_TASK);
        PendingIntent pending = PendingIntent.getActivity(this, request, intent,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_ONE_SHOT
                        | PendingIntent.FLAG_CANCEL_CURRENT);
        mPendingLaunch = pending;
        factory.get().create(this, getMainExecutor(), taskView -> {
            if (request != mRequest || isDestroyed()) {
                pending.cancel();
                taskView.release();
                return;
            }
            mTaskView = taskView;
            taskView.setListener(getMainExecutor(), new TaskView.Listener() {
                @Override
                public void onInitialized() {
                    if (request != mRequest) {
                        pending.cancel();
                        return;
                    }
                    Rect bounds = new Rect();
                    taskView.getBoundsOnScreen(bounds);
                    try {
                        taskView.startActivity(pending, null, ActivityOptions.makeBasic(), bounds);
                    } catch (RuntimeException failure) {
                        pending.cancel();
                        showMessage(R.string.drivedeck_app_incompatible);
                    }
                }

                @Override
                public void onTaskCreated(int taskId, ComponentName name) {
                    if (request == mRequest) {
                        mTaskId = taskId;
                        mPendingLaunch = null;
                    } else {
                        removeTask(taskId);
                    }
                }

                @Override
                public void onTaskRemovalStarted(int taskId) {
                    if (request == mRequest) {
                        mTaskId = -1;
                        closeOverlay();
                    }
                }

                @Override
                public void onBackPressedOnTaskRoot(int taskId) {
                    if (request == mRequest) closeOverlay();
                }
            });
            taskView.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) ->
                    taskView.onLocationChanged());
            mPanel.addView(taskView, new FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT));
        });
        mPanel.postDelayed(() -> {
            if (request == mRequest && mTaskId < 0 && !isDestroyed()) {
                pending.cancel();
                showMessage(R.string.drivedeck_app_incompatible);
            }
        }, 8000);
    }

    private void showMessage(int message) {
        showOverlay(getText(R.string.drivedeck_apps));
        TextView label = text(getString(message), 18, MUTED);
        label.setGravity(Gravity.CENTER);
        label.setPadding(dp(24), dp(12), dp(24), dp(12));
        mPanel.addView(label, new FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT));
    }

    private void clearPanel() {
        mRequest++;
        if (mPendingLaunch != null) {
            mPendingLaunch.cancel();
            mPendingLaunch = null;
        }
        if (mTaskId >= 0) {
            removeTask(mTaskId);
            mTaskId = -1;
        }
        if (mTaskView != null) {
            mTaskView.release();
            mTaskView = null;
        }
        mPanel.removeAllViews();
    }

    private static void removeTask(int taskId) {
        try {
            ActivityTaskManager.getService().removeTask(taskId);
        } catch (RemoteException ignored) {
            // The task may already have been removed with its organizer.
        }
    }

    @Override
    public void onBackPressed() {
        closeOverlay();
    }

    @Override
    protected void onDestroy() {
        clearPanel();
        super.onDestroy();
    }

    private void addDockButton(LinearLayout dock, int label, Runnable action) {
        Button button = button(getText(label));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(dp(120), dp(46));
        params.setMarginEnd(dp(8));
        dock.addView(button, params);
        button.setOnClickListener(view -> action.run());
    }

    private Button button(CharSequence label) {
        Button button = new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextColor(TEXT);
        button.setTextSize(16);
        button.setBackground(new RippleDrawable(
                ColorStateList.valueOf(0x408ac5ff), panel(SURFACE), null));
        return button;
    }

    private TextView text(CharSequence label, int size, int color) {
        TextView view = new TextView(this);
        view.setText(label);
        view.setTextSize(size);
        view.setTextColor(color);
        return view;
    }

    private LinearLayout column() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        return layout;
    }

    private GradientDrawable panel(int color) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(16));
        return drawable;
    }

    private int dp(int size) {
        return Math.round(size * getResources().getDisplayMetrics().density);
    }
}
