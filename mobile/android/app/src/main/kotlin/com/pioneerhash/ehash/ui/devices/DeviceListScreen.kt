package com.pioneerhash.ehash.ui.devices

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.ehash.R
import com.pioneerhash.ehash.model.BitaxeDevice

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DeviceListScreen(
    viewModel: DeviceListViewModel = viewModel(),
    onSetupTranslator: () -> Unit = {},
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    var showManualDialog by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        viewModel.startScan()
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.device_list_title)) },
                actions = {
                    IconButton(onClick = { viewModel.refresh() }) {
                        Icon(Icons.Default.Refresh, contentDescription = stringResource(R.string.refresh))
                    }
                }
            )
        },
        floatingActionButton = {
            FloatingActionButton(onClick = { showManualDialog = true }) {
                Icon(Icons.Default.Add, contentDescription = stringResource(R.string.add_device))
            }
        }
    ) { padding ->
        PullToRefreshBox(
            isRefreshing = uiState.isScanning,
            onRefresh = { viewModel.refresh() },
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
        ) {
            when {
                uiState.devices.isEmpty() && uiState.isScanning -> {
                    ScanningState(modifier = Modifier.fillMaxSize())
                }
                uiState.devices.isEmpty() && uiState.error != null -> {
                    ErrorState(modifier = Modifier.fillMaxSize())
                }
                uiState.devices.isEmpty() -> {
                    EmptyState(modifier = Modifier.fillMaxSize())
                }
                else -> {
                    DeviceList(
                        devices = uiState.devices,
                        onSetupTranslator = onSetupTranslator,
                    )
                }
            }
        }
    }

    if (showManualDialog) {
        ManualIpDialog(
            onDismiss = { showManualDialog = false },
            onConfirm = { ip ->
                showManualDialog = false
                viewModel.addManualDevice(ip)
            }
        )
    }
}

@Composable
private fun DeviceList(
    devices: List<BitaxeDevice>,
    onSetupTranslator: () -> Unit,
) {
    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Show "Setup Translator" card when there are unconfigured devices
        // (devices whose stratumUrl doesn't look like a local Translator)
        val hasUnconfigured = devices.any { device ->
            device.stratumUrl.isBlank() || !device.stratumUser.startsWith("hpub")
        }
        if (hasUnconfigured) {
            item(key = "setup_translator") {
                SetupTranslatorCard(onClick = onSetupTranslator)
            }
        }

        items(devices, key = { it.ip }) { device ->
            DeviceCard(device = device)
        }
    }
}

@Composable
private fun DeviceCard(device: BitaxeDevice) {
    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = device.hostname,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    text = device.model,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Spacer(modifier = Modifier.height(8.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                InfoChip(
                    label = stringResource(R.string.hashrate_label),
                    value = formatHashrate(device.hashrate),
                )
                InfoChip(
                    label = stringResource(R.string.temp_label),
                    value = stringResource(R.string.temp_value, device.temperature),
                )
                InfoChip(
                    label = stringResource(R.string.best_diff_label),
                    value = formatDifficulty(device.bestDiff),
                )
            }

            if (device.stratumUrl.isNotBlank()) {
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = stringResource(R.string.pool_label, device.stratumUrl),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun InfoChip(label: String, value: String) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            text = value,
            style = MaterialTheme.typography.bodyLarge,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun ScanningState(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        CircularProgressIndicator()
        Spacer(modifier = Modifier.height(16.dp))
        Text(
            text = stringResource(R.string.scanning_message),
            style = MaterialTheme.typography.bodyLarge,
        )
    }
}

@Composable
private fun ErrorState(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.no_devices_message),
            style = MaterialTheme.typography.bodyLarge,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.no_devices_hint),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun EmptyState(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier,
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.empty_state_message),
            style = MaterialTheme.typography.bodyLarge,
        )
    }
}

@Composable
private fun SetupTranslatorCard(onClick: () -> Unit) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = MaterialTheme.colorScheme.primaryContainer,
        ),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = stringResource(R.string.setup_translator),
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.onPrimaryContainer,
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = stringResource(R.string.setup_translator_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = 0.8f),
            )
            Spacer(modifier = Modifier.height(12.dp))
            Button(
                onClick = onClick,
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.primary,
                ),
            ) {
                Text(stringResource(R.string.setup_translator))
            }
        }
    }
}

@Composable
private fun ManualIpDialog(
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    var ipText by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.manual_ip_title)) },
        text = {
            OutlinedTextField(
                value = ipText,
                onValueChange = { ipText = it },
                label = { Text(stringResource(R.string.manual_ip_hint)) },
                singleLine = true,
            )
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirm(ipText.trim()) },
                enabled = ipText.isNotBlank(),
            ) {
                Text(stringResource(R.string.connect))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        },
    )
}

private fun formatHashrate(ghPerSec: Double): String {
    return when {
        ghPerSec >= 1000.0 -> String.format("%.1f TH/s", ghPerSec / 1000.0)
        ghPerSec >= 1.0 -> String.format("%.1f GH/s", ghPerSec)
        else -> String.format("%.0f MH/s", ghPerSec * 1000.0)
    }
}

private fun formatDifficulty(diff: Double): String {
    return when {
        diff >= 1_000_000_000 -> String.format("%.2fG", diff / 1_000_000_000)
        diff >= 1_000_000 -> String.format("%.2fM", diff / 1_000_000)
        diff >= 1_000 -> String.format("%.1fK", diff / 1_000)
        else -> String.format("%.0f", diff)
    }
}
