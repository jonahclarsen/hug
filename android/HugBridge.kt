package com.jonahclarsen.hug

import android.Manifest
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import org.json.JSONObject
import java.lang.ref.WeakReference
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZonedDateTime

object HugBridge {
    private var activity: WeakReference<MainActivity>? = null
    @JvmStatic external fun initialize()

    fun attach(value: MainActivity) {
        activity = WeakReference(value)
        initialize()
        Reminders.schedule(value)
    }

    @JvmStatic fun action(action: String, data: String): String {
        val app = activity?.get() ?: return "Open Hug first."
        return when (action) {
            "reminder-settings" -> Reminders.read(app).toString()
            "save-reminders" -> {
                val settings = JSONObject(data)
                Reminders.save(app, settings)
                if (!settings.getBoolean("enabled")) return "Reminders off"
                if (Build.VERSION.SDK_INT >= 33 &&
                    app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                    app.runOnUiThread { app.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 10) }
                    return "Allow notifications when Android asks."
                }
                if (Build.VERSION.SDK_INT >= 31 && !app.getSystemService(AlarmManager::class.java).canScheduleExactAlarms()) {
                    return "Android may delay reminders. Enable precise alarms in system settings."
                }
                "Reminders saved"
            }
            "exact-reminders" -> {
                if (Build.VERSION.SDK_INT >= 31 && !app.getSystemService(AlarmManager::class.java).canScheduleExactAlarms()) {
                    app.runOnUiThread {
                        app.startActivity(Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:${app.packageName}")))
                    }
                }
                ""
            }
            "update", "auto-update" -> HugUpdater.check(app, action == "update")
            else -> "Unknown action"
        }
    }
}

object Reminders {
    private const val alarmId = 41
    private const val notificationId = 42
    const val alarmAction = "com.jonahclarsen.hug.FOOD_REMINDER"
    private const val channel = "food-reminders"

    private fun prefs(context: Context) = context.getSharedPreferences("reminders", Context.MODE_PRIVATE)

    fun read(context: Context): JSONObject = JSONObject()
        .put("enabled", prefs(context).getBoolean("enabled", false))
        .put("interval", prefs(context).getInt("interval", 60))
        .put("start", prefs(context).getString("start", "09:00"))
        .put("end", prefs(context).getString("end", "21:00"))

    private fun alarm(context: Context) = PendingIntent.getBroadcast(
        context, alarmId, Intent(context, ReminderReceiver::class.java).setAction(alarmAction),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    )

    fun save(context: Context, settings: JSONObject) {
        val interval = settings.getInt("interval")
        require(interval in 1..1440)
        val start = LocalTime.parse(settings.getString("start"))
        val end = LocalTime.parse(settings.getString("end"))
        prefs(context).edit()
            .putBoolean("enabled", settings.getBoolean("enabled"))
            .putInt("interval", interval)
            .putString("start", start.toString())
            .putString("end", end.toString())
            .apply()
        context.getSystemService(NotificationManager::class.java).cancel(notificationId)
        schedule(context)
    }

    private fun window(date: LocalDate, start: LocalTime, end: LocalTime, now: ZonedDateTime): Pair<ZonedDateTime, ZonedDateTime> {
        val first = date.atTime(start).atZone(now.zone)
        val last = (if (end > start) date else date.plusDays(1)).atTime(end).atZone(now.zone)
        return Pair(first, last)
    }

    private fun settings(context: Context): Triple<LocalTime, LocalTime, Long> {
        val values = read(context)
        return Triple(LocalTime.parse(values.getString("start")), LocalTime.parse(values.getString("end")),
            values.getLong("interval"))
    }

    @Synchronized fun schedule(context: Context) {
        val manager = context.getSystemService(AlarmManager::class.java)
        val intent = alarm(context)
        manager.cancel(intent)
        if (!prefs(context).getBoolean("enabled", false)) return
        val now = ZonedDateTime.now()
        val (start, end, minutes) = settings(context)
        var next: ZonedDateTime? = null
        for (offset in -1L..1L) {
            val (first, last) = window(now.toLocalDate().plusDays(offset), start, end, now)
            var candidate = first
            while (!candidate.isAfter(now) && candidate.isBefore(last)) candidate = candidate.plusMinutes(minutes)
            if (candidate.isAfter(now) && candidate.isBefore(last) && (next == null || candidate.isBefore(next))) next = candidate
        }
        val time = next?.toInstant()?.toEpochMilli() ?: return
        if (Build.VERSION.SDK_INT < 31 || manager.canScheduleExactAlarms()) {
            try {
                manager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, intent)
                return
            } catch (_: SecurityException) { }
        }
        manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, intent)
    }

    fun notify(context: Context) {
        if (!prefs(context).getBoolean("enabled", false)) return
        val now = ZonedDateTime.now()
        val (start, end, _) = settings(context)
        val within = (-1L..0L).any {
            val (first, last) = window(now.toLocalDate().plusDays(it), start, end, now)
            !now.isBefore(first) && now.isBefore(last)
        }
        if (!within) return
        val manager = context.getSystemService(NotificationManager::class.java)
        if (!manager.areNotificationsEnabled()) return
        manager.createNotificationChannel(NotificationChannel(channel, "Food reminders", NotificationManager.IMPORTANCE_DEFAULT))
        val tap = PendingIntent.getActivity(context, notificationId, Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        manager.cancel(notificationId)
        manager.notify(notificationId, Notification.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_food_reminder)
            .setContentTitle("What did you eat?")
            .setContentText("Open Hug to log your food.")
            .setContentIntent(tap)
            .setAutoCancel(true)
            .build())
    }
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Reminders.alarmAction) Reminders.notify(context)
        Reminders.schedule(context)
    }
}
