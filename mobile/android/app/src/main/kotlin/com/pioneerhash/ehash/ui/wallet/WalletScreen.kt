package com.pioneerhash.ehash.ui.wallet

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.ehash.R
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TrancheBalance

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WalletScreen(
    viewModel: WalletViewModel = viewModel(),
    onNavigateToMelt: (keysetId: String) -> Unit = {},
    onNavigateToBackup: () -> Unit = {},
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.wallet_title)) },
                actions = {
                    IconButton(onClick = { viewModel.refresh() }) {
                        Icon(
                            Icons.Default.Refresh,
                            contentDescription = stringResource(R.string.refresh),
                        )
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

            // Total balance card
            state.balance?.let { balance ->
                item {
                    TotalBalanceCard(
                        estimatedSats = balance.estimatedSats.toLong(),
                        btcPriceUsd = state.btcPriceUsd,
                    )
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
        }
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
                    text = stringResource(R.string.wallet_token_count, tranche.ehash),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = stringResource(R.string.sats_value, tranche.estimatedSats),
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
