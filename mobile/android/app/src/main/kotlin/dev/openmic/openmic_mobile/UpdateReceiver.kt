package dev.openmic.openmic_mobile

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import androidx.core.app.NotificationCompat
import java.io.File
import java.util.Locale

/** Installs a downloaded version of this app over itself. */
class UpdateReceiver : BroadcastReceiver() {
    companion object {
        private const val CHANNEL_ID = "openmic_update"
        private const val NOTIFICATION_ID = 2

        /** Called when Android gives up or the person says no. */
        var onFailure: (() -> Unit)? = null

        /** Slow: copies the whole file. Success ends this process. */
        fun install(context: Context, apk: File) {
            val installer = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
            params.setAppPackageName(context.packageName)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                // Android still asks when it wants to, such as the first time.
                params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
            val id = installer.createSession(params)
            try {
                installer.openSession(id).use { session ->
                    session.openWrite("OpenMic.apk", 0, apk.length()).use { out ->
                        apk.inputStream().use { it.copyTo(out) }
                        session.fsync(out)
                    }
                    // Android fills in the answer, so it has to be mutable.
                    val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                    val answer = PendingIntent.getBroadcast(
                        context, id, Intent(context, UpdateReceiver::class.java),
                        PendingIntent.FLAG_UPDATE_CURRENT or mutable
                    )
                    session.commit(answer.intentSender)
                }
            } catch (e: Exception) {
                installer.abandonSession(id)
                throw e
            }
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) return sayUpdated(context)
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val question = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                if (question == null) onFailure?.invoke()
                else context.startActivity(question.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            PackageInstaller.STATUS_SUCCESS -> {}
            else -> onFailure?.invoke()
        }
    }

    /** Android closes the app to replace it, and won't let it reopen itself. */
    private fun sayUpdated(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        val portuguese = Locale.getDefault().language == "pt"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager.createNotificationChannel(
                NotificationChannel(
                    CHANNEL_ID,
                    if (portuguese) "Atualizações" else "Updates",
                    NotificationManager.IMPORTANCE_DEFAULT
                )
            )
        }
        val open = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE
        )
        manager.notify(
            NOTIFICATION_ID,
            NotificationCompat.Builder(context, CHANNEL_ID)
                .setContentTitle(if (portuguese) "OpenMic atualizado" else "OpenMic was updated")
                .setContentText(if (portuguese) "Toque para abrir" else "Tap to open")
                .setSmallIcon(R.mipmap.ic_launcher)
                .setContentIntent(open)
                .setAutoCancel(true)
                .build()
        )
    }
}
