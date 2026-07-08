package com.pioneerhash.ehash.ui.dashboard

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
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
import com.pioneerhash.ehash.model.BitaxeDevice
import com.pioneerhash.ehash.ui.wallet.MeltingDeadlineBanner
import com.pioneerhash.ehash.ui.wallet.computeMeltingAlerts

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DashboardScreen(
    viewModel: DashboardViewModel = viewModel(),
    onNavigateBack: () -> Unit,
    onNavigateToLogs: () -> Unit = {},
    onNavigateToMelt: (keysetId: String) -> Unit = {},
    onNavigateToMinerSetup: () -> Unit = {},
    onNavigateToDevice: (ip: String, port: Int) -> Unit = { _, _ -> },
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()

    LaunchedEffect(Unit) {
        viewModel.refreshLocalMiners()
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.dashboard_title)) },
                actions = {
                    if (state.isPaired) {
                        IconButton(onClick = onNavigateToLogs) {
                            Icon(
                                Icons.Default.List,
                                contentDescription = stringResource(R.string.logs_button),
                            )
                        }
                    }
                },
            )
        }
    ) { padding ->
        // Show full-screen setup prompt only when no daemon paired AND no miners discovered
        if (!state.isPaired && state.localMiners.isEmpty()) {
            MiningSetupRequired(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding),
                onSetup = onNavigateToMinerSetup,
            )
            return@Scaffold
        }

        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
            contentPadding = PaddingValues(vertical = 16.dp),
        ) {
            // Local miners section — always show discovered miners
            if (state.localMiners.isNotEmpty()) {
                item {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = stringResource(R.string.local_miners_title),
                            style = MaterialTheme.typography.titleMedium,
                        )
                        if (state.isRefreshingMiners) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(20.dp),
                                strokeWidth = 2.dp,
                            )
                        } else {
                            IconButton(onClick = { viewModel.refreshLocalMiners() }) {
                                Icon(
                                    Icons.Default.Refresh,
                                    contentDescription = stringResource(R.string.local_miners_refresh),
                                )
                            }
                        }
                    }
                }
                // Network mismatch warning banner
                if (state.networkMismatch) {
                    item {
                        NetworkMismatchBanner()
                    }
                }
                items(state.localMiners, key = { it.ip }) { device ->
                    val isUnreachable = device.ip in state.unreachableMiners
                    LocalMinerCard(
                        device = device,
                        myHpub = state.myHpub,
                        isUnreachable = isUnreachable,
                        onClick = { onNavigateToDevice(device.ip, device.port) },
                    )
                }
            }

            // Daemon connection section (only when paired)
            if (state.isPaired) {
                item {
                    ConnectionBadge(connectionState = state.connectionState)
                }

                item {
                    MiningStatsCard(state = state)
                }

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
            } else {
                // Not paired — show a compact setup card instead of blocking the whole screen
                item {
                    DaemonSetupCard(onSetup = onNavigateToMinerSetup)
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
                    text = stringResource(R.string.sats_value, balance.estimatedSats.toLong()),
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
                    text = stringResource(R.string.ehash_value, balance.totalEhash.toLong()),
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
                                tranche.trancheIndex.toInt(),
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

@Composable
private fun DaemonSetupCard(onSetup: () -> Unit) {
    OutlinedCard(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = stringResource(R.string.daemon_setup_card_title),
                style = MaterialTheme.typography.titleSmall,
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = stringResource(R.string.daemon_setup_card_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(modifier = Modifier.height(12.dp))
            FilledTonalButton(onClick = onSetup) {
                Text(stringResource(R.string.mining_setup_button))
            }
        }
    }
}

@Composable
private fun LocalMinerCard(
    device: BitaxeDevice,
    myHpub: String?,
    isUnreachable: Boolean = false,
    onClick: () -> Unit = {},
) {
    val status = when {
        myHpub != null && device.stratumUser.startsWith(myHpub) -> "mine"
        device.stratumUser.startsWith("hpub") -> "other_hpub"
        device.stratumUser.isNotBlank() -> "external"
        else -> "unconfigured"
    }
    val statusText = if (isUnreachable) {
        stringResource(R.string.local_miner_unreachable)
    } else {
        when (status) {
            "other_hpub" -> stringResource(R.string.config_status_other_hpub)
            "external" -> stringResource(R.string.config_status_external)
            else -> stringResource(R.string.config_status_unconfigured)
        }
    }
    val statusColor = if (isUnreachable) {
        MaterialTheme.colorScheme.onSurfaceVariant
    } else {
        when (status) {
            "other_hpub" -> MaterialTheme.colorScheme.tertiary
            "external" -> MaterialTheme.colorScheme.onSurfaceVariant
            else -> MaterialTheme.colorScheme.error
        }
    }

    OutlinedCard(
        onClick = onClick,
        modifier = Modifier
            .fillMaxWidth()
            .then(if (isUnreachable) Modifier.alpha(0.5f) else Modifier),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(device.hostname, style = MaterialTheme.typography.titleSmall)
                    Text(
                        "${device.model} · ${device.ip}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Surface(
                    shape = MaterialTheme.shapes.small,
                    color = statusColor.copy(alpha = 0.12f),
                ) {
                    Text(
                        text = statusText,
                        style = MaterialTheme.typography.labelSmall,
                        color = statusColor,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                    )
                }
            }
            if (device.stratumUrl.isNotBlank()) {
                Spacer(modifier = Modifier.height(4.dp))
                Text(
                    text = stringResource(R.string.local_miner_current_pool, device.stratumUrl),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun NetworkMismatchBanner() {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.errorContainer,
        ),
    ) {
        Row(
            modifier = Modifier.padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                Icons.Default.Warning,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onErrorContainer,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(
                text = stringResource(R.string.network_mismatch_warning),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
        }
    }
}

@Composable
private fun MiningSetupRequired(
    modifier: Modifier = Modifier,
    onSetup: () -> Unit,
) {
    Column(
        modifier = modifier.padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.dashboard_title),
            style = MaterialTheme.typography.headlineMedium,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.mining_setup_required),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(32.dp))
        FilledTonalButton(onClick = onSetup) {
            Text(stringResource(R.string.mining_setup_button))
        }
    }
}
