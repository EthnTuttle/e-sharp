package com.pioneerhash.ehash.ui.dashboard

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.ehash.R
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.ui.wallet.MeltingDeadlineBanner
import com.pioneerhash.ehash.ui.wallet.computeMeltingAlerts

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardScreen(
    viewModel: DashboardViewModel = viewModel(),
    onNavigateBack: () -> Unit,
    onNavigateToLogs: () -> Unit = {},
    onNavigateToMelt: (keysetId: String) -> Unit = {},
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.dashboard_title)) },
                actions = {
                    IconButton(onClick = onNavigateToLogs) {
                        Icon(
                            Icons.Default.List,
                            contentDescription = stringResource(R.string.logs_button),
                        )
                    }
                    if (state.connectionState is ConnectionState.Error ||
                        state.connectionState is ConnectionState.Disconnected
                    ) {
                        IconButton(onClick = { viewModel.reconnect() }) {
                            Icon(
                                Icons.Default.Refresh,
                                contentDescription = stringResource(R.string.reconnect),
                            )
                        }
                    }
                },
            )
        }
    ) { padding ->
        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            contentPadding = PaddingValues(vertical = 16.dp),
        ) {
            // Connection badge
            item {
                ConnectionBadge(connectionState = state.connectionState)
            }

            // Mining stats card
            item {
                MiningStatsCard(state = state)
            }

            // Workers breakdown
            if (state.workers.isNotEmpty()) {
                item {
                    Text(
                        text = stringResource(R.string.workers_title),
                        style = MaterialTheme.typography.titleMedium,
                        modifier = Modifier.padding(top = 8.dp),
                    )
                }
                items(state.workers) { worker ->
                    WorkerCard(worker = worker)
                }
            }

            // Melting deadline alert — prominently placed above token balance
            if (state.tokenBalance != null) {
                val meltingAlerts = computeMeltingAlerts(
                    tranches = state.tokenBalance!!.tranches,
                    currentHeight = state.currentHeight,
                )
                if (meltingAlerts.isNotEmpty()) {
                    item {
                        MeltingDeadlineBanner(
                            alerts = meltingAlerts,
                            onMeltNow = { trancheIndex ->
                                onNavigateToMelt(trancheIndex.toString())
                            },
                        )
                    }
                }
            }

            // Token balance card
            if (state.tokenBalance != null) {
                item {
                    TokenBalanceCard(state = state)
                }
            }
        }
    }
}

@Composable
private fun ConnectionBadge(connectionState: ConnectionState) {
    val (color, label) = when (connectionState) {
        is ConnectionState.Connected -> Color(0xFF4CAF50) to stringResource(R.string.status_connected)
        is ConnectionState.Connecting -> Color(0xFFFFC107) to stringResource(R.string.status_connecting)
        is ConnectionState.Disconnected -> Color(0xFFF44336) to stringResource(R.string.status_disconnected)
        is ConnectionState.Error -> Color(0xFFF44336) to stringResource(R.string.status_error)
    }

    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.padding(vertical = 4.dp),
    ) {
        Box(
            modifier = Modifier
                .size(12.dp)
                .clip(CircleShape)
                .background(color)
        )
        Spacer(modifier = Modifier.width(8.dp))
        Text(
            text = label,
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (connectionState is ConnectionState.Error) {
            Spacer(modifier = Modifier.width(8.dp))
            Text(
                text = connectionState.message,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.error,
            )
        }
    }
}

@Composable
private fun MiningStatsCard(state: DashboardUiState) {
    val status = state.miningStatus

    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
        ) {
            Text(
                text = stringResource(R.string.mining_stats_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(12.dp))

            if (status == null) {
                Text(
                    text = stringResource(R.string.waiting_for_data),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            } else {
                // Hashrate
                StatRow(
                    label = stringResource(R.string.total_hashrate),
                    value = stringResource(R.string.hashrate_value_gh, status.hashrate),
                )
                // Shares
                StatRow(
                    label = stringResource(R.string.shares_label),
                    value = stringResource(
                        R.string.shares_value,
                        status.sharesAccepted,
                        status.sharesSubmitted,
                    ),
                )
                // Uptime
                StatRow(
                    label = stringResource(R.string.uptime_label),
                    value = formatUptime(status.uptimeSecs),
                )
                // Mode
                StatRow(
                    label = stringResource(R.string.mode_label),
                    value = status.mode,
                )
            }
        }
    }
}

@Composable
private fun StatRow(label: String, value: String) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
        )
    }
}

@Composable
private fun WorkerCard(worker: WorkerInfo) {
    OutlinedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column {
                Text(
                    text = worker.name,
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Medium,
                )
                Text(
                    text = stringResource(R.string.shares_accepted_short, worker.sharesAccepted),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Text(
                text = stringResource(R.string.hashrate_value_gh, worker.hashrate),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

@Composable
private fun TokenBalanceCard(state: DashboardUiState) {
    val balance = state.tokenBalance ?: return

    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
        ) {
            Text(
                text = stringResource(R.string.token_balance_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(12.dp))

            // Total estimated sats
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = stringResource(R.string.estimated_sats_label),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = stringResource(R.string.sats_value, balance.estimatedSats),
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Bold,
                )
            }

            Spacer(modifier = Modifier.height(4.dp))

            // Total ehash tokens
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = stringResource(R.string.total_ehash_label),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = stringResource(R.string.ehash_value, balance.totalEhash),
                    style = MaterialTheme.typography.bodySmall,
                )
            }

            if (balance.tranches.isNotEmpty()) {
                Spacer(modifier = Modifier.height(12.dp))
                HorizontalDivider()
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = stringResource(R.string.tranches_label),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(modifier = Modifier.height(4.dp))
                balance.tranches.forEach { tranche ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 2.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = stringResource(
                                R.string.tranche_entry,
                                tranche.trancheIndex,
                                tranche.keysetState.displayName(),
                            ),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        Text(
                            text = stringResource(R.string.sats_value, tranche.estimatedSats),
                            style = MaterialTheme.typography.bodySmall,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                }
            }
        }
    }
}

/**
 * Format uptime in seconds to a human-readable string (e.g. "1d 2h 34m").
 */
private fun formatUptime(seconds: Long): String {
    val days = seconds / 86_400
    val hours = (seconds % 86_400) / 3_600
    val minutes = (seconds % 3_600) / 60
    return buildString {
        if (days > 0) append("${days}d ")
        if (hours > 0) append("${hours}h ")
        append("${minutes}m")
    }.trim()
}

/**
 * User-facing display name for keyset states.
 */
private fun KeysetStateInfo.displayName(): String = when (this) {
    is KeysetStateInfo.Active -> "Active"
    is KeysetStateInfo.Calculating -> "Calculating"
    is KeysetStateInfo.Melting -> "Melting"
    is KeysetStateInfo.Expired -> "Expired"
}
