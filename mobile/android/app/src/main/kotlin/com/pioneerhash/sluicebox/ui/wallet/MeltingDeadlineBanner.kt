package com.pioneerhash.sluicebox.ui.wallet

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.pioneerhash.sluicebox.R
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TrancheBalance

/**
 * Data class representing a melting deadline alert for a specific tranche.
 */
data class MeltingDeadlineAlert(
    val trancheIndex: UInt,
    val ehashAmount: ULong,
    val estimatedSats: ULong,
    val remainingSeconds: Long,
    val isUrgent: Boolean, // true when < 48 hours remain
)

/**
 * Average seconds per Bitcoin block (10 minutes).
 */
private const val SECS_PER_BLOCK = 600L

/**
 * Threshold below which the alert becomes urgent (48 hours in seconds).
 */
private const val URGENT_THRESHOLD_SECS = 48L * 3600L

/**
 * Compute melting deadline alerts from a list of tranche balances.
 *
 * @param tranches Current tranche balances from the mint.
 * @param currentHeight Estimated current Bitcoin block height (or null if unknown).
 */
fun computeMeltingAlerts(
    tranches: List<TrancheBalance>,
    currentHeight: ULong?,
): List<MeltingDeadlineAlert> {
    if (currentHeight == null) return emptyList()

    return tranches
        .filter { it.keysetState is KeysetStateInfo.Melting && it.ehash > 0u.toULong() }
        .mapNotNull { tranche ->
            val melting = tranche.keysetState as KeysetStateInfo.Melting
            val expiresAt = melting.expiresAtHeight
            if (expiresAt <= currentHeight) {
                // Already expired or at expiry
                MeltingDeadlineAlert(
                    trancheIndex = tranche.trancheIndex,
                    ehashAmount = tranche.ehash,
                    estimatedSats = tranche.estimatedSats,
                    remainingSeconds = 0L,
                    isUrgent = true,
                )
            } else {
                val blocksRemaining = (expiresAt - currentHeight).toLong()
                val secsRemaining = blocksRemaining * SECS_PER_BLOCK
                MeltingDeadlineAlert(
                    trancheIndex = tranche.trancheIndex,
                    ehashAmount = tranche.ehash,
                    estimatedSats = tranche.estimatedSats,
                    remainingSeconds = secsRemaining,
                    isUrgent = secsRemaining < URGENT_THRESHOLD_SECS,
                )
            }
        }
        .sortedBy { it.remainingSeconds }
}

/**
 * Format remaining seconds into a human-readable duration string.
 */
fun formatTimeRemaining(context: android.content.Context, seconds: Long): String {
    val days = seconds / 86_400
    val hours = (seconds % 86_400) / 3_600
    val minutes = (seconds % 3_600) / 60

    return when {
        days > 0 -> context.getString(R.string.melting_deadline_days, days.toInt())
        hours > 0 -> context.getString(R.string.melting_deadline_hours, hours.toInt())
        else -> context.getString(R.string.melting_deadline_minutes, minutes.toInt())
    }
}

/**
 * Banner card displayed when tokens are in a melting keyset approaching expiry.
 * Shows time remaining, amount at stake, and a "Melt Now" action button.
 *
 * Color escalates from amber/orange (>48h) to red (<48h remaining).
 */
@Composable
fun MeltingDeadlineBanner(
    alerts: List<MeltingDeadlineAlert>,
    onMeltNow: (trancheIndex: UInt) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (alerts.isEmpty()) return

    val context = androidx.compose.ui.platform.LocalContext.current

    for (alert in alerts) {
        val baseColor = if (alert.isUrgent) {
            Color(0xFFF44336) // Red for urgent
        } else {
            Color(0xFFFF9800) // Orange/amber for normal warning
        }

        // Pulse animation for urgent alerts
        val animatedColor by animateColorAsState(
            targetValue = if (alert.isUrgent) {
                Color(0xFFD32F2F)
            } else {
                baseColor
            },
            animationSpec = if (alert.isUrgent) {
                infiniteRepeatable(
                    animation = tween(1000),
                    repeatMode = RepeatMode.Reverse,
                )
            } else {
                tween(0)
            },
            label = "deadline_color",
        )

        val containerColor = animatedColor.copy(alpha = 0.12f)
        val contentColor = animatedColor

        Card(
            modifier = modifier
                .fillMaxWidth()
                .padding(vertical = 4.dp),
            shape = RoundedCornerShape(12.dp),
            colors = CardDefaults.cardColors(
                containerColor = containerColor,
            ),
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
            ) {
                // Title row with warning icon
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "⚠️", // Warning emoji
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(
                        text = stringResource(R.string.melting_deadline_title),
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.Bold,
                        color = contentColor,
                    )
                }

                Spacer(modifier = Modifier.height(8.dp))

                // Message with amount and time
                val timeStr = formatTimeRemaining(context, alert.remainingSeconds)
                val messageRes = if (alert.isUrgent) {
                    R.string.melting_deadline_urgent_message
                } else {
                    R.string.melting_deadline_message
                }
                Text(
                    text = stringResource(messageRes, alert.ehashAmount.toLong(), timeStr),
                    style = MaterialTheme.typography.bodyMedium,
                    color = contentColor.copy(alpha = 0.87f),
                )

                // Estimated sats at stake
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    text = stringResource(R.string.sats_value, alert.estimatedSats.toLong()),
                    style = MaterialTheme.typography.bodySmall,
                    fontWeight = FontWeight.Medium,
                    color = contentColor.copy(alpha = 0.7f),
                )

                Spacer(modifier = Modifier.height(12.dp))

                // Action button
                Button(
                    onClick = { onMeltNow(alert.trancheIndex) },
                    modifier = Modifier.fillMaxWidth(),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = contentColor,
                        contentColor = Color.White,
                    ),
                ) {
                    Text(
                        text = stringResource(R.string.melting_deadline_melt_now),
                        fontWeight = FontWeight.Bold,
                    )
                }
            }
        }
    }
}
