package dev.creeper.launcher;

/**
 * Foreground service that keeps active Minecraft version/add-on downloads and
 * live multiplayer connections running when Creeper Launcher is backgrounded.
 */
public final class CreeperBackgroundService extends android.app.Service {
    public static final String ACTION_UPDATE = "dev.creeper.launcher.ACTION_BG_UPDATE";
    public static final String ACTION_STOP_ALL = "dev.creeper.launcher.ACTION_BG_STOP_ALL";

    public static final String EXTRA_DOWNLOAD_ACTIVE = "download_active";
    public static final String EXTRA_DOWNLOAD_TITLE = "download_title";
    public static final String EXTRA_DOWNLOAD_DETAIL = "download_detail";
    public static final String EXTRA_DOWNLOAD_PROGRESS = "download_progress";
    public static final String EXTRA_HAS_DOWNLOAD = "has_download";

    public static final String EXTRA_MULTIPLAYER_ACTIVE = "multiplayer_active";
    public static final String EXTRA_SERVER_NAME = "server_name";
    public static final String EXTRA_HAS_MULTIPLAYER = "has_multiplayer";

    private static final String CHANNEL_ID = "creeper_background";
    private static final int NOTIFICATION_ID = 4201;

    private static final Object STATE_LOCK = new Object();
    private static boolean sDownloadActive = false;
    private static String sDownloadTitle = "";
    private static String sDownloadDetail = "";
    private static int sDownloadProgress = -1;
    private static boolean sMultiplayerActive = false;
    private static String sServerName = "";

    private android.os.PowerManager.WakeLock wakeLock;
    private android.net.wifi.WifiManager.WifiLock wifiLock;
    private boolean foregroundStarted = false;

    public static void updateDownload(
            android.content.Context context,
            boolean active,
            String title,
            String detail,
            int progressPct) {
        if (context == null) {
            return;
        }
        final boolean shouldRun;
        synchronized (STATE_LOCK) {
            sDownloadActive = active;
            sDownloadTitle = title != null ? title : "";
            sDownloadDetail = detail != null ? detail : "";
            sDownloadProgress = progressPct;
            shouldRun = sDownloadActive || sMultiplayerActive;
        }
        android.content.Context appContext =
                context.getApplicationContext() != null ? context.getApplicationContext() : context;
        android.content.Intent intent = new android.content.Intent(appContext, CreeperBackgroundService.class);
        intent.setAction(shouldRun ? ACTION_UPDATE : ACTION_STOP_ALL);
        intent.putExtra(EXTRA_HAS_DOWNLOAD, true);
        intent.putExtra(EXTRA_DOWNLOAD_ACTIVE, active);
        intent.putExtra(EXTRA_DOWNLOAD_TITLE, title != null ? title : "");
        intent.putExtra(EXTRA_DOWNLOAD_DETAIL, detail != null ? detail : "");
        intent.putExtra(EXTRA_DOWNLOAD_PROGRESS, progressPct);
        dispatch(appContext, intent, shouldRun);
    }

    public static void updateMultiplayer(
            android.content.Context context, boolean active, String serverName) {
        if (context == null) {
            return;
        }
        final boolean shouldRun;
        synchronized (STATE_LOCK) {
            sMultiplayerActive = active;
            sServerName = serverName != null ? serverName : "";
            shouldRun = sDownloadActive || sMultiplayerActive;
        }
        android.content.Context appContext =
                context.getApplicationContext() != null ? context.getApplicationContext() : context;
        android.content.Intent intent = new android.content.Intent(appContext, CreeperBackgroundService.class);
        intent.setAction(shouldRun ? ACTION_UPDATE : ACTION_STOP_ALL);
        intent.putExtra(EXTRA_HAS_MULTIPLAYER, true);
        intent.putExtra(EXTRA_MULTIPLAYER_ACTIVE, active);
        intent.putExtra(EXTRA_SERVER_NAME, serverName != null ? serverName : "");
        dispatch(appContext, intent, shouldRun);
    }

    public static void stopAll(android.content.Context context) {
        if (context == null) {
            return;
        }
        synchronized (STATE_LOCK) {
            sDownloadActive = false;
            sDownloadTitle = "";
            sDownloadDetail = "";
            sDownloadProgress = -1;
            sMultiplayerActive = false;
            sServerName = "";
        }
        android.content.Context appContext =
                context.getApplicationContext() != null ? context.getApplicationContext() : context;
        try {
            appContext.stopService(new android.content.Intent(appContext, CreeperBackgroundService.class));
        } catch (Throwable ignored) {
        }
    }

    private static void dispatch(
            android.content.Context appContext, android.content.Intent intent, boolean shouldRun) {
        try {
            if (!shouldRun) {
                appContext.stopService(intent);
                return;
            }
            if (android.os.Build.VERSION.SDK_INT >= 26) {
                appContext.startForegroundService(intent);
            } else {
                appContext.startService(intent);
            }
        } catch (Throwable err) {
            android.util.Log.w("CreeperBackground", "Service dispatch failed: " + err.getMessage());
        }
    }

    @Override
    public void onCreate() {
        super.onCreate();
        ensureChannel();
    }

    @Override
    public int onStartCommand(android.content.Intent intent, int flags, int startId) {
        String action = intent != null ? intent.getAction() : null;
        if (ACTION_STOP_ALL.equals(action)) {
            shutdownSelf();
            return START_NOT_STICKY;
        }

        final boolean downloadActive;
        final String downloadTitle;
        final String downloadDetail;
        final int downloadProgress;
        final boolean multiplayerActive;
        final String serverName;
        synchronized (STATE_LOCK) {
            if (intent != null) {
                if (intent.getBooleanExtra(EXTRA_HAS_DOWNLOAD, false)) {
                    sDownloadActive = intent.getBooleanExtra(EXTRA_DOWNLOAD_ACTIVE, sDownloadActive);
                    String t = intent.getStringExtra(EXTRA_DOWNLOAD_TITLE);
                    String d = intent.getStringExtra(EXTRA_DOWNLOAD_DETAIL);
                    if (t != null) sDownloadTitle = t;
                    if (d != null) sDownloadDetail = d;
                    sDownloadProgress = intent.getIntExtra(EXTRA_DOWNLOAD_PROGRESS, sDownloadProgress);
                }
                if (intent.getBooleanExtra(EXTRA_HAS_MULTIPLAYER, false)) {
                    sMultiplayerActive =
                            intent.getBooleanExtra(EXTRA_MULTIPLAYER_ACTIVE, sMultiplayerActive);
                    String s = intent.getStringExtra(EXTRA_SERVER_NAME);
                    if (s != null) sServerName = s;
                }
            }
            downloadActive = sDownloadActive;
            downloadTitle = sDownloadTitle;
            downloadDetail = sDownloadDetail;
            downloadProgress = sDownloadProgress;
            multiplayerActive = sMultiplayerActive;
            serverName = sServerName;
        }

        if (!downloadActive && !multiplayerActive) {
            shutdownSelf();
            return START_NOT_STICKY;
        }

        acquireLocks();
        android.app.Notification notification = buildNotification(
                downloadActive,
                downloadTitle,
                downloadDetail,
                downloadProgress,
                multiplayerActive,
                serverName);
        try {
            if (android.os.Build.VERSION.SDK_INT >= 29) {
                startForeground(
                        NOTIFICATION_ID,
                        notification,
                        android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
            } else {
                startForeground(NOTIFICATION_ID, notification);
            }
            foregroundStarted = true;
        } catch (Throwable err) {
            android.util.Log.w("CreeperBackground", "startForeground failed: " + err.getMessage());
        }
        return START_STICKY;
    }

    @Override
    public void onTaskRemoved(android.content.Intent rootIntent) {
        shutdownSelf();
        super.onTaskRemoved(rootIntent);
    }

    @Override
    public void onDestroy() {
        releaseLocks();
        foregroundStarted = false;
        super.onDestroy();
    }

    @Override
    public android.os.IBinder onBind(android.content.Intent intent) {
        return null;
    }

    private void shutdownSelf() {
        releaseLocks();
        if (foregroundStarted) {
            try {
                if (android.os.Build.VERSION.SDK_INT >= 24) {
                    stopForeground(STOP_FOREGROUND_REMOVE);
                } else {
                    stopForeground(true);
                }
            } catch (Throwable ignored) {
            }
            foregroundStarted = false;
        }
        stopSelf();
    }

    private void ensureChannel() {
        if (android.os.Build.VERSION.SDK_INT < 26) {
            return;
        }
        try {
            android.app.NotificationManager nm =
                    (android.app.NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            if (nm == null) {
                return;
            }
            android.app.NotificationChannel channel = new android.app.NotificationChannel(
                    CHANNEL_ID,
                    "Downloads & Multiplayer",
                    android.app.NotificationManager.IMPORTANCE_LOW);
            channel.setDescription("Keeps downloads and multiplayer connections active in background");
            channel.setShowBadge(false);
            channel.setSound(null, null);
            nm.createNotificationChannel(channel);
        } catch (Throwable ignored) {
        }
    }

    @SuppressWarnings("deprecation")
    private android.app.Notification buildNotification(
            boolean downloadActive,
            String downloadTitle,
            String downloadDetail,
            int downloadProgress,
            boolean multiplayerActive,
            String serverName) {
        String title;
        String text;
        if (downloadActive) {
            title = (downloadTitle != null && !downloadTitle.isEmpty())
                    ? downloadTitle
                    : "Downloading Minecraft files";
            if (downloadProgress >= 0 && downloadProgress <= 100) {
                text = (downloadDetail != null && !downloadDetail.isEmpty())
                        ? downloadProgress + "% \u2022 " + downloadDetail
                        : downloadProgress + "% completed";
            } else {
                text = (downloadDetail != null && !downloadDetail.isEmpty())
                        ? downloadDetail
                        : "Downloading in background...";
            }
        } else {
            title = "Connected to Multiplayer";
            text = (serverName != null && !serverName.isEmpty())
                    ? "Server: " + serverName + " (active in background)"
                    : "Keeping multiplayer connection alive in background";
        }

        android.content.Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
        if (launch == null) {
            launch = new android.content.Intent(this, CreeperLauncherActivity.class);
        }
        launch.addFlags(
                android.content.Intent.FLAG_ACTIVITY_NEW_TASK
                        | android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP
                        | android.content.Intent.FLAG_ACTIVITY_REORDER_TO_FRONT);
        int piFlags = android.app.PendingIntent.FLAG_UPDATE_CURRENT;
        if (android.os.Build.VERSION.SDK_INT >= 23) {
            piFlags |= android.app.PendingIntent.FLAG_IMMUTABLE;
        }
        android.app.PendingIntent contentIntent =
                android.app.PendingIntent.getActivity(this, 0, launch, piFlags);

        android.app.Notification.Builder builder = android.os.Build.VERSION.SDK_INT >= 26
                ? new android.app.Notification.Builder(this, CHANNEL_ID)
                : new android.app.Notification.Builder(this);
        builder.setContentTitle(title)
                .setContentText(text)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(contentIntent);
        if (!downloadActive) {
            builder.setSmallIcon(android.R.drawable.stat_notify_sync);
        } else if (downloadProgress >= 0 && downloadProgress <= 100) {
            builder.setProgress(100, downloadProgress, false);
        } else {
            builder.setProgress(100, 0, true);
        }
        if (android.os.Build.VERSION.SDK_INT >= 31) {
            builder.setForegroundServiceBehavior(
                    android.app.Notification.FOREGROUND_SERVICE_IMMEDIATE);
        }
        return builder.build();
    }

    @SuppressWarnings("deprecation")
    private void acquireLocks() {
        try {
            if (wakeLock == null) {
                android.os.PowerManager pm =
                        (android.os.PowerManager) getSystemService(POWER_SERVICE);
                if (pm != null) {
                    wakeLock = pm.newWakeLock(
                            android.os.PowerManager.PARTIAL_WAKE_LOCK,
                            "CreeperLauncher:BackgroundKeepAlive");
                    wakeLock.setReferenceCounted(false);
                }
            }
            if (wakeLock != null && !wakeLock.isHeld()) {
                wakeLock.acquire(4L * 60L * 60L * 1000L);
            }
        } catch (Throwable err) {
            android.util.Log.w("CreeperBackground", "WakeLock acquire failed: " + err.getMessage());
        }
        try {
            if (wifiLock == null) {
                android.net.wifi.WifiManager wm = (android.net.wifi.WifiManager)
                        getApplicationContext().getSystemService(WIFI_SERVICE);
                if (wm != null) {
                    int mode = android.os.Build.VERSION.SDK_INT >= 29
                            ? android.net.wifi.WifiManager.WIFI_MODE_FULL_LOW_LATENCY
                            : android.net.wifi.WifiManager.WIFI_MODE_FULL_HIGH_PERF;
                    wifiLock = wm.createWifiLock(mode, "CreeperLauncher:BackgroundWifi");
                    wifiLock.setReferenceCounted(false);
                }
            }
            if (wifiLock != null && !wifiLock.isHeld()) {
                wifiLock.acquire();
            }
        } catch (Throwable err) {
            android.util.Log.w("CreeperBackground", "WifiLock acquire failed: " + err.getMessage());
        }
    }

    private void releaseLocks() {
        if (wakeLock != null) {
            try {
                if (wakeLock.isHeld()) {
                    wakeLock.release();
                }
            } catch (Throwable ignored) {
            }
            wakeLock = null;
        }
        if (wifiLock != null) {
            try {
                if (wifiLock.isHeld()) {
                    wifiLock.release();
                }
            } catch (Throwable ignored) {
            }
            wifiLock = null;
        }
    }
}
