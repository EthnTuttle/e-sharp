package com.pioneerhash.ehash.ui.wallet

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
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
    onRemoveExpired: (UInt) -> Unit = {},
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val deviceState by deviceListViewModel.uiState.collectAsStateWithLifecycle()

    // Track locally dismissed expired tranches
    var dismissedTranches by remember { mutableStateOf(setOf<UInt>()) }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.wallet_title)) },
                actions = {
                    if (state.connectionMode != ConnectionMode.NotConnected) {
                        if (!state.backupCompleted) {
                            IconButton(onClick = onNavigateToBackup) {
                                BadgedBox(
                                    badge = {
                                        Badge()
                                    }
                                ) {
                                    Icon(
                                        Icons.Default.Warning,
                                        contentDescription = stringResource(R.string.wallet_backup_badge),
                                        tint = MaterialTheme.colorScheme.error,
                                    )
                                }
                            }
                        }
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

        // Show re-pair prompt when paired but missing mint node ID
        if (state.connectionMode == ConnectionMode.RepairNeeded) {
            RepairNeededPrompt(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(padding),
                onConnectMint = onConnectMint,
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

            // Block height mismatch warning
            if (state.blockHeightMismatch) {
                item {
                    Card(
                        colors = CardDefaults.cardColors(
                            containerColor = MaterialTheme.colorScheme.secondaryContainer,
                        ),
                    ) {
                        Column(modifier = Modifier.padding(16.dp)) {
                            Text(
                                text = stringResource(R.string.wallet_block_mismatch_title),
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onSecondaryContainer,
                            )
                            state.blockHeightMismatchDetail?.let { detail ->
                                Spacer(modifier = Modifier.height(4.dp))
                                Text(
                                    text = detail,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSecondaryContainer,
                                )
                            }
                        }
                    }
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

                // Tranche carousel (HorizontalPager)
                val trancheNames = listOf("Iron", "Bronze", "Silver", "Gold")
                val sortedTranches = balance.tranches
                    .filter { it.trancheIndex !in dismissedTranches }
                    .sortedBy { tranche ->
                        when (tranche.keysetState) {
                            is KeysetStateInfo.Active -> 0
                            is KeysetStateInfo.Calculating -> 1
                            is KeysetStateInfo.Melting -> 2
                            is KeysetStateInfo.Expired -> 3
                        }
                    }

                if (sortedTranches.isNotEmpty()) {
                    item {
                        val pagerState = rememberPagerState(pageCount = { sortedTranches.size })

                        Column {
                            HorizontalPager(
                                state = pagerState,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(280.dp),
                                contentPadding = PaddingValues(horizontal = 8.dp),
                                pageSpacing = 12.dp,
                            ) { page ->
                                val tranche = sortedTranches[page]
                                val trancheName = trancheNames.getOrElse(tranche.trancheIndex.toInt()) {
                                    "Tranche #${tranche.trancheIndex}"
                                }
                                TrancheCard(
                                    trancheName = trancheName,
                                    tranche = tranche,
                                    currentHeight = state.currentHeight,
                                    onMeltAll = { onNavigateToMelt(tranche.trancheIndex.toString()) },
                                    onRemove = {
                                        dismissedTranches = dismissedTranches + tranche.trancheIndex
                                        onRemoveExpired(tranche.trancheIndex)
                                    },
                                )
                            }

                            // Page indicator dots
                            if (sortedTranches.size > 1) {
                                Spacer(modifier = Modifier.height(12.dp))
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.Center,
                                ) {
                                    repeat(sortedTranches.size) { index ->
                                        val isSelected = pagerState.currentPage == index
                                        Box(
                                            modifier = Modifier
                                                .padding(horizontal = 4.dp)
                                                .size(if (isSelected) 10.dp else 8.dp)
                                                .clip(CircleShape)
                                                .background(
                                                    if (isSelected) MaterialTheme.colorScheme.primary
                                                    else MaterialTheme.colorScheme.outlineVariant
                                                ),
                                        )
                                    }
                                }
                            }
                        }
                    }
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
                ConnectionMode.RepairNeeded -> "Re-pair needed"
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
    currentHeight: ULong?,
    onMeltAll: () -> Unit,
    onRemove: () -> Unit,
) {
    // Calculate decay progress for Melting state
    val decayProgress = when (val keysetState = tranche.keysetState) {
        is KeysetStateInfo.Melting -> {
            if (currentHeight != null && keysetState.expiresAtHeight > currentHeight) {
                val blocksRemaining = (keysetState.expiresAtHeight - currentHeight).toFloat()
                // Estimate total window as 144 blocks if we don't have the start
                val totalWindow = 144f
                (blocksRemaining / totalWindow).coerceIn(0f, 1f)
            } else {
                0f
            }
        }
        else -> 1f
    }

    val isExpired = tranche.keysetState is KeysetStateInfo.Expired
    val isMelting = tranche.keysetState is KeysetStateInfo.Melting

    val alphaValue = when {
        isExpired -> 0.5f
        isMelting -> lerp(0.5f, 1.0f, decayProgress)
        else -> 1f
    }

    ElevatedCard(
        modifier = Modifier
            .fillMaxWidth()
            .fillMaxHeight()
            .graphicsLayer {
                alpha = alphaValue
            },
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

            // Block height info based on state
            Spacer(modifier = Modifier.height(8.dp))
            when (val keysetState = tranche.keysetState) {
                is KeysetStateInfo.Melting -> {
                    Text(
                        text = stringResource(R.string.wallet_expires_at_block, keysetState.expiresAtHeight.toLong()),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (currentHeight != null && keysetState.expiresAtHeight > currentHeight) {
                        val blocksRemaining = (keysetState.expiresAtHeight - currentHeight).toLong()
                        Text(
                            text = stringResource(R.string.wallet_blocks_remaining, blocksRemaining),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.primary,
                            fontWeight = FontWeight.Medium,
                        )
                    }
                }
                is KeysetStateInfo.Calculating -> {
                    Text(
                        text = stringResource(R.string.wallet_started_at_block, keysetState.startedAtHeight.toLong()),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                is KeysetStateInfo.Expired -> {
                    // Forfeited sats
                    Text(
                        text = stringResource(R.string.wallet_expired_forfeited, tranche.estimatedSats.toLong()),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                    Spacer(modifier = Modifier.height(4.dp))
                    Text(
                        text = stringResource(R.string.wallet_expired_thank_you),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        fontWeight = FontWeight.Medium,
                    )
                }
                else -> {}
            }

            Spacer(modifier = Modifier.height(12.dp))

            // Action buttons based on state
            when {
                isMelting -> {
                    Button(
                        onClick = onMeltAll,
                        modifier = Modifier.fillMaxWidth(),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = MaterialTheme.colorScheme.primary,
                        ),
                    ) {
                        Text(stringResource(R.string.wallet_melt_all))
                    }
                }
                isExpired -> {
                    OutlinedButton(
                        onClick = onRemove,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.wallet_expired_remove))
                    }
                }
                tranche.keysetState is KeysetStateInfo.Active || tranche.keysetState is KeysetStateInfo.Calculating -> {
                    // No action button for active/calculating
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

@Composable
private fun RepairNeededPrompt(
    modifier: Modifier = Modifier,
    onConnectMint: () -> Unit,
) {
    Column(
        modifier = modifier.padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.wallet_repair_needed),
            style = MaterialTheme.typography.headlineMedium,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.wallet_repair_description),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(32.dp))
        FilledTonalButton(
            onClick = onConnectMint,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(stringResource(R.string.scan_daemon_qr))
        }
    }
}
