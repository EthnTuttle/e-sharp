package com.pioneerhash.ehash.ui.wallet

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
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
import com.pioneerhash.ehash.core.TrancheBalance
import com.pioneerhash.ehash.ui.devices.DeviceListViewModel

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WalletScreen(
    viewModel: WalletViewModel = viewModel(),
    deviceListViewModel: DeviceListViewModel = viewModel(),
    onNavigateToMelt: (keysetId: String) -> Unit = {},
    onNavigateToBackup: () -> Unit = {},
    onConnectMint: () -> Unit = {},
    onEnterMintManually: () -> Unit = {},
    onNavigateToMinerSetup: () -> Unit = {},
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val deviceState by deviceListViewModel.uiState.collectAsStateWithLifecycle()

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.wallet_title)) },
                actions = {
                    if (state.connectionMode != ConnectionMode.NotConnected) {
                        IconButton(onClick = { viewModel.refresh() }) {
                            Icon(
                                Icons.Default.Refresh,
                                contentDescription = stringResource(R.string.refresh),
                            )
                        }
                    }
                },
            )
        }
    ) { padding ->
        if (state.isLoading) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding),
                contentAlignment = Alignment.Center,
            ) {
                CircularProgressIndicator()
            }
            return@Scaffold
        }

        // Show connect prompt when not connected to any mint
        if (state.connectionMode == ConnectionMode.NotConnected) {
            MintConnectPrompt(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding),
                onConnectMint = onConnectMint,
                onEnterManually = onEnterMintManually,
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
            // Error banner
            state.error?.let { error ->
                item {
                    Card(
                        colors = CardDefaults.cardColors(
                            containerColor = MaterialTheme.colorScheme.errorContainer,
                        ),
                    ) {
                        Text(
                            text = error,
                            modifier = Modifier.padding(16.dp),
                            color = MaterialTheme.colorScheme.onErrorContainer,
                        )
                    }
                }
            }

            // Connection status
            state.connectedName?.let { name ->
                item {
                    ConnectionStatusRow(
                        mode = state.connectionMode,
                        name = name,
                    )
                }
            }

            // Total balance card
            state.balance?.let { balance ->
                item {
                    TotalBalanceCard(
                        estimatedSats = balance.estimatedSats.toLong(),
                        btcPriceUsd = state.btcPriceUsd,
                    )
                }

                // Subtle "last minted" indicator
                state.lastMintedAt?.let { mintedAt ->
                    item {
                        LastMintedLabel(mintedAtMillis = mintedAt)
                    }
                }

                // Melting deadline alerts — show before tranche cards for visibility
                val meltingAlerts = computeMeltingAlerts(
                    tranches = balance.tranches,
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

                // Tranche cards
                val trancheNames = listOf("Iron", "Bronze", "Silver", "Gold")
                items(balance.tranches) { tranche ->
                    val trancheName = trancheNames.getOrElse(tranche.trancheIndex.toInt()) {
                        "Tranche #${tranche.trancheIndex}"
                    }
                    TrancheCard(
                        trancheName = trancheName,
                        tranche = tranche,
                        onMelt = { onNavigateToMelt(tranche.trancheIndex.toString()) },
                    )
                }

                // Auto-melt settings
                item {
                    AutoMeltSettings()
                }

                // Keyset lifecycle timeline
                item {
                    KeysetLifecycleTimeline()
                }

                // Backup button
                item {
                    OutlinedButton(
                        onClick = onNavigateToBackup,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.wallet_backup_button))
                    }
                }
            }

            // "Add Miners" card when no devices discovered
            if (deviceState.devices.isEmpty()) {
                item {
                    AddMinersCard(onClick = onNavigateToMinerSetup)
                }
            }
        }
    }
}

@Composable
private fun AddMinersCard(onClick: () -> Unit) {
    ElevatedCard(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick),
    ) {
        Row(
            modifier = Modifier
                .padding(16.dp)
                .fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(
                Icons.Default.Add,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = stringResource(R.string.wallet_add_miners_title),
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = stringResource(R.string.wallet_add_miners_hint),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

@Composable
private fun ConnectionStatusRow(
    mode: ConnectionMode,
    name: String,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .size(8.dp)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.primary),
        )
        Text(
            text = when (mode) {
                ConnectionMode.DaemonProxied -> name
                ConnectionMode.DirectMint -> "Mint $name"
                ConnectionMode.NotConnected -> "Not connected"
            },
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun TotalBalanceCard(
    estimatedSats: Long,
    btcPriceUsd: Double,
) {
    // Convert sats to fiat: sats / 100_000_000 * btcPriceUsd
    val fiatValue = estimatedSats.toDouble() / 100_000_000.0 * btcPriceUsd

    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = stringResource(R.string.wallet_total_balance),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = stringResource(R.string.sats_value, estimatedSats),
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = stringResource(R.string.wallet_fiat_value, fiatValue),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun TrancheCard(
    trancheName: String,
    tranche: TrancheBalance,
    onMelt: () -> Unit,
) {
    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = trancheName,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
                KeysetStateBadge(state = tranche.keysetState)
            }

            Spacer(modifier = Modifier.height(12.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = stringResource(R.string.wallet_token_count, tranche.ehash.toLong()),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = stringResource(R.string.sats_value, tranche.estimatedSats.toLong()),
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Medium,
                )
            }

            if (tranche.keysetState is KeysetStateInfo.Melting) {
                Spacer(modifier = Modifier.height(12.dp))
                Button(
                    onClick = onMelt,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(stringResource(R.string.wallet_melt_button))
                }
            }
        }
    }
}

@Composable
private fun KeysetStateBadge(state: KeysetStateInfo) {
    val (color, label) = when (state) {
        is KeysetStateInfo.Active -> Color(0xFF4CAF50) to stringResource(R.string.keyset_active)
        is KeysetStateInfo.Calculating -> Color(0xFFFFC107) to stringResource(R.string.keyset_calculating)
        is KeysetStateInfo.Melting -> Color(0xFF2196F3) to stringResource(R.string.keyset_melting)
        is KeysetStateInfo.Expired -> Color(0xFF9E9E9E) to stringResource(R.string.keyset_expired)
    }

    Surface(
        shape = RoundedCornerShape(12.dp),
        color = color.copy(alpha = 0.15f),
    ) {
        Text(
            text = label,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            style = MaterialTheme.typography.labelSmall,
            color = color,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

@Composable
private fun KeysetLifecycleTimeline() {
    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
        ) {
            Text(
                text = stringResource(R.string.wallet_lifecycle_title),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(12.dp))

            // Timeline row
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TimelineStep(
                    label = stringResource(R.string.keyset_active),
                    color = Color(0xFF4CAF50),
                    isFirst = true,
                )
                TimelineConnector()
                TimelineStep(
                    label = stringResource(R.string.keyset_calculating),
                    color = Color(0xFFFFC107),
                )
                TimelineConnector()
                TimelineStep(
                    label = stringResource(R.string.keyset_melting),
                    color = Color(0xFF2196F3),
                )
                TimelineConnector()
                TimelineStep(
                    label = stringResource(R.string.keyset_expired),
                    color = Color(0xFF9E9E9E),
                    isLast = true,
                )
            }
        }
    }
}

@Composable
private fun RowScope.TimelineStep(
    label: String,
    color: Color,
    isFirst: Boolean = false,
    isLast: Boolean = false,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(16.dp)
                .clip(CircleShape)
                .background(color),
        )
        Spacer(modifier = Modifier.height(4.dp))
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun RowScope.TimelineConnector() {
    Box(
        modifier = Modifier
            .height(2.dp)
            .weight(1f)
            .padding(horizontal = 2.dp)
            .background(MaterialTheme.colorScheme.outlineVariant),
    )
}

@Composable
private fun MintConnectPrompt(
    modifier: Modifier = Modifier,
    onConnectMint: () -> Unit,
    onEnterManually: () -> Unit,
) {
    Column(
        modifier = modifier.padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.mint_connect_title),
            style = MaterialTheme.typography.headlineMedium,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.mint_connect_hint),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(32.dp))

        FilledTonalButton(
            onClick = onConnectMint,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(stringResource(R.string.mint_connect_scan))
        }
        Spacer(modifier = Modifier.height(16.dp))
        OutlinedButton(
            onClick = onEnterManually,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(stringResource(R.string.mint_connect_manual))
        }
    }
}

@Composable
private fun LastMintedLabel(mintedAtMillis: Long) {
    val elapsedMs = System.currentTimeMillis() - mintedAtMillis
    val elapsedSecs = elapsedMs / 1000L

    val relativeText = when {
        elapsedSecs < 60 -> stringResource(R.string.wallet_last_minted_just_now)
        elapsedSecs < 3600 -> stringResource(R.string.wallet_last_minted_minutes, (elapsedSecs / 60).toInt())
        elapsedSecs < 86400 -> stringResource(R.string.wallet_last_minted_hours, (elapsedSecs / 3600).toInt())
        else -> stringResource(R.string.wallet_last_minted_days, (elapsedSecs / 86400).toInt())
    }

    Text(
        text = stringResource(R.string.wallet_last_minted, relativeText),
        modifier = Modifier.fillMaxWidth(),
        style = MaterialTheme.typography.labelSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
    )
}
