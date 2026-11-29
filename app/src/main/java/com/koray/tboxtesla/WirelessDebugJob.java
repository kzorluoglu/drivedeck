package com.koray.tboxtesla;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.util.Log;

import java.io.BufferedReader;
import java.io.InputStreamReader;

/**
 * Switches wireless debugging on once a Wi-Fi is up. At boot the receiver runs before the box has joined its
 * Wi-Fi, and Android switches wireless debugging straight off again when there is no trusted Wi-Fi. This job
 * waits for the Wi-Fi instead: once after every boot (retried until it sticks) and every 15 minutes, so it also
 * comes back after the box was on another network, without DriveDeck being the home screen.
 */
public class WirelessDebugJob extends JobService {
    private static final int ONCE = 8765;
    private static final int PERIODIC = 8766;
    private final Handler handler = new Handler(Looper.getMainLooper());

    static void schedule(Context context) {
        JobScheduler scheduler = context.getSystemService(JobScheduler.class);
        ComponentName service = new ComponentName(context, WirelessDebugJob.class);
        scheduler.schedule(new JobInfo.Builder(ONCE, service)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED)
                .setBackoffCriteria(10_000, JobInfo.BACKOFF_POLICY_LINEAR)
                .build());
        if (scheduler.getPendingJob(PERIODIC) == null) {
            scheduler.schedule(new JobInfo.Builder(PERIODIC, service)
                    .setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED)
                    .setPeriodic(15 * 60 * 1000)
                    .setPersisted(true)
                    .build());
        }
    }

    /**
     * True when adbd really listens for wireless connections. After a restart the setting can still read 1
     * while adbd never opened its port, so the setting alone is not enough.
     */
    static boolean isListening() {
        try {
            Process process = Runtime.getRuntime().exec(new String[]{"getprop", "service.adb.tls.port"});
            try (BufferedReader reader = new BufferedReader(new InputStreamReader(process.getInputStream()))) {
                String port = reader.readLine();
                return port != null && !port.trim().isEmpty() && !port.trim().equals("0");
            }
        } catch (Exception e) {
            return false;
        }
    }

    @Override
    public boolean onStartJob(JobParameters params) {
        // a few seconds after the Wi-Fi came up; a listening adbd is left alone so open sessions stay
        handler.postDelayed(() -> {
            if (isListening()) {
                jobFinished(params, false);
                return;
            }
            // the setting may be stuck at 1 without adbd listening, only a change from 0 to 1 starts it
            if (WirelessDebug.enable(this)) {
                Settings.Global.putInt(getContentResolver(), "adb_wifi_enabled", 0);
            }
            handler.postDelayed(() -> {
                WirelessDebug.enable(this);
                handler.postDelayed(() -> {
                    boolean on = isListening();
                    Log.i("WirelessDebug", "job " + params.getJobId() + ": wireless debugging " + (on ? "on" : "still off"));
                    jobFinished(params, !on && params.getJobId() == ONCE);
                }, 5000);
            }, 1500);
        }, 3000);
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters params) {
        handler.removeCallbacksAndMessages(null);
        return params.getJobId() == ONCE;
    }
}
