package com.pioneerhash.sluicebox.notifications

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.core.app.NotificationCompat
import com.pioneerhash.sluicebox.R
import com.pioneerhash.ehash.core.KeysetStateInfo

/**
 * Manages notifications for token events and keyset state transitions.
 */
class EhashNotificationManager(private val context: Context) {

    companion object {
        private const val CHANNEL_ID = "ehash_tokens"
        private const val CHANNEL_NAME = "Token Events"
        private const val CHANNEL_DESCRIPTION = "Notifications for token receipts and state changes"
        private const val CHANNEL_DEADLINE_ID = "ehash_deadlines"
        private const val CHANNEL_DEADLINE_NAME = "Melt Deadlines"
        private const val CHANNEL_DEADLINE_DESCRIPTION = "Urgent alerts when tokens are approaching expiry"
        private const val NOTIFICATION_ID_TOKEN_BASE = 1000
        private const val NOTIFICATION_ID_KEYSET_BASE = 2000
        private const val NOTIFICATION_ID_DEADLINE = 3000
    }

    private val notificationManager =
        context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    init {
        createNotificationChannel()
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                CHANNEL_NAME,
                NotificationManager.IMPORTANCE_DEFAULT,
            ).apply {
                description = CHANNEL_DESCRIPTION
            }
            notificationManager.createNotificationChannel(channel)

            val deadlineChannel = NotificationChannel(
                CHANNEL_DEADLINE_ID,
                CHANNEL_DEADLINE_NAME,
                NotificationManager.IMPORTANCE_HIGH,
            ).apply {
                description = CHANNEL_DEADLINE_DESCRIPTION
            }
            notificationManager.createNotificationChannel(deadlineChannel)
        }
    }

    /**
     * Show a notification when tokens are received.
     */
    fun notifyTokenReceived(amount: Long, trancheIndex: Int) {
        val notification = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_launcher_foreground)
            .setContentTitle(context.getString(R.string.notification_token_received_title))
            .setContentText(
                context.getString(R.string.notification_token_received_body, amount, trancheIndex)
            )
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .setAutoCancel(true)
            .build()

        notificationManager.notify(
            NOTIFICATION_ID_TOKEN_BASE + trancheIndex,
            notification,
        )
    }

    /**
     * Show a notification when a keyset changes state.
     */
    fun notifyKeysetStateChange(keysetId: String, newState: KeysetStateInfo) {
        val stateLabel = when (newState) {
            is KeysetStateInfo.Active -> context.getString(R.string.keyset_active)
            is KeysetStateInfo.Calculating -> context.getString(R.string.keyset_calculating)
            is KeysetStateInfo.Melting -> context.getString(R.string.keyset_melting)
            is KeysetStateInfo.Expired -> context.getString(R.string.keyset_expired)
        }

        val notification = NotificationCompat.Builder(context, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_launcher_foreground)
            .setContentTitle(context.getString(R.string.notification_keyset_state_title))
            .setContentText(
                context.getString(R.string.notification_keyset_state_body, keysetId, stateLabel)
            )
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .setAutoCancel(true)
            .build()

        notificationManager.notify(
            NOTIFICATION_ID_KEYSET_BASE + keysetId.hashCode().and(0xFFF),
            notification,
        )
    }

    /**
     * Show a high-priority notification when tokens are approaching their melt deadline.
     * Fires when less than 48 hours remain before tokens become unmeltable.
     */
    fun notifyMeltDeadlineApproaching(ehashAmount: Long, remainingSeconds: Long) {
        val timeStr = formatRemainingTime(remainingSeconds)

        val notification = NotificationCompat.Builder(context, CHANNEL_DEADLINE_ID)
            .setSmallIcon(R.drawable.ic_launcher_foreground)
            .setContentTitle(context.getString(R.string.notification_melt_deadline_title))
            .setContentText(
                context.getString(R.string.notification_melt_deadline_body, ehashAmount, timeStr)
            )
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setAutoCancel(true)
            .build()

        notificationManager.notify(NOTIFICATION_ID_DEADLINE, notification)
    }

    /**
     * Format remaining seconds into a human-readable duration.
     */
    private fun formatRemainingTime(seconds: Long): String {
        val days = seconds / 86_400
        val hours = (seconds % 86_400) / 3_600
        val minutes = (seconds % 3_600) / 60

        return when {
            days > 0 -> context.getString(R.string.melting_deadline_days, days.toInt())
            hours > 0 -> context.getString(R.string.melting_deadline_hours, hours.toInt())
            else -> context.getString(R.string.melting_deadline_minutes, minutes.toInt())
        }
    }
}
