package com.pioneerhash.ehash.notifications

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.os.Build
import androidx.core.app.NotificationCompat
import com.pioneerhash.ehash.R
import com.pioneerhash.ehash.daemon.KeysetState

/**
 * Manages notifications for token events and keyset state transitions.
 */
class EhashNotificationManager(private val context: Context) {

    companion object {
        private const val CHANNEL_ID = "ehash_tokens"
        private const val CHANNEL_NAME = "Token Events"
        private const val CHANNEL_DESCRIPTION = "Notifications for token receipts and state changes"
        private const val NOTIFICATION_ID_TOKEN_BASE = 1000
        private const val NOTIFICATION_ID_KEYSET_BASE = 2000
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
    fun notifyKeysetStateChange(keysetId: String, newState: KeysetState) {
        val stateLabel = when (newState) {
            KeysetState.Active -> context.getString(R.string.keyset_active)
            KeysetState.Calculating -> context.getString(R.string.keyset_calculating)
            KeysetState.Melting -> context.getString(R.string.keyset_melting)
            KeysetState.Expired -> context.getString(R.string.keyset_expired)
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
}
