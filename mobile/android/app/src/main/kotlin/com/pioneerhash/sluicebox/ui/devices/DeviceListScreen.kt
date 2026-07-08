package com.pioneerhash.sluicebox.ui.devices

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Warning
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
import com.pioneerhash.sluicebox.R
import com.pioneerhash.sluicebox.model.BitaxeDevice

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DeviceListScreen(
    viewModel: DeviceListViewModel = viewModel(),
    onSetupTranslator: () -> Unit = {},
    onSkipToWallet: () -> Unit = {},
    onNavigateBack: () -> Unit = {},
    onNavigateToDevice: (String, Int) -> Unit = { _, _ -> },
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
                        warningMessage = uiState.warningMessage,
                        onSetupTranslator = onSetupTranslator,
                        onDeviceClick = onNavigateToDevice,
                        onLabelChanged = { ip, label ->
                            viewModel.updateDeviceLabel(ip, label)
                        },
                        onRemoveDevice = { ip ->
                            viewModel.removeDevice(ip)
                        },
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
    warningMessage: String?,
    onSetupTranslator: () -> Unit,
    onDeviceClick: (String, Int) -> Unit,
    onLabelChanged: (String, String?) -> Unit,
    onRemoveDevice: (String) -> Unit,
) {
    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Earning silence warning banner
        if (warningMessage == "earning_silence") {
            item(key = "earning_warning") {
                EarningSilenceWarningCard()
            }
        }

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
            DeviceCard(
                device = device,
                onDeviceClick = { onDeviceClick(device.ip, device.port) },
                onLabelChanged = { label -> onLabelChanged(device.ip, label) },
                onRemove = { onRemoveDevice(device.ip) },
            )
        }
    }
}

@Composable
private fun EarningSilenceWarningCard() {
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
                text = stringResource(R.string.earning_silence_warning),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
        }
    }
}

@Composable
private fun DeviceCard(
    device: BitaxeDevice,
    onDeviceClick: () -> Unit,
    onLabelChanged: (String?) -> Unit,
    onRemove: () -> Unit,
) {
    var showLabelDialog by remember { mutableStateOf(false) }
    var showRemoveDialog by remember { mutableStateOf(false) }

    ElevatedCard(
        onClick = onDeviceClick,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    if (device.label != null) {
                        Text(
                            text = device.label,
                            style = MaterialTheme.typography.titleMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = device.hostname,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    } else {
                        Text(
                            text = device.hostname,
                            style = MaterialTheme.typography.titleMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                IconButton(
                    onClick = { showLabelDialog = true },
                    modifier = Modifier.size(32.dp),
                ) {
                    Icon(
                        Icons.Default.Edit,
                        contentDescription = stringResource(R.string.device_label_edit),
                        modifier = Modifier.size(18.dp),
                    )
                }
                Spacer(modifier = Modifier.width(4.dp))
                IconButton(
                    onClick = { showRemoveDialog = true },
                    modifier = Modifier.size(32.dp),
                ) {
                    Icon(
                        Icons.Default.Close,
                        contentDescription = stringResource(R.string.device_remove),
                        modifier = Modifier.size(18.dp),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Spacer(modifier = Modifier.width(4.dp))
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

    if (showLabelDialog) {
        LabelEditDialog(
            currentLabel = device.label,
            onDismiss = { showLabelDialog = false },
            onConfirm = { newLabel ->
                showLabelDialog = false
                onLabelChanged(newLabel.ifBlank { null })
            },
        )
    }

    if (showRemoveDialog) {
        RemoveDeviceDialog(
            deviceName = device.label ?: device.hostname,
            onDismiss = { showRemoveDialog = false },
            onConfirm = {
                showRemoveDialog = false
                onRemove()
            },
        )
    }
}

@Composable
private fun LabelEditDialog(
    currentLabel: String?,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    var labelText by remember { mutableStateOf(currentLabel ?: "") }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.device_label_edit)) },
        text = {
            OutlinedTextField(
                value = labelText,
                onValueChange = { labelText = it },
                label = { Text(stringResource(R.string.device_label_hint)) },
                singleLine = true,
            )
        },
        confirmButton = {
            TextButton(onClick = { onConfirm(labelText.trim()) }) {
                Text(stringResource(R.string.device_label_save))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        },
    )
}

@Composable
private fun RemoveDeviceDialog(
    deviceName: String,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.device_remove_title)) },
        text = { Text(stringResource(R.string.device_remove_confirm, deviceName)) },
        confirmButton = {
            TextButton(
                onClick = onConfirm,
                colors = ButtonDefaults.textButtonColors(
                    contentColor = MaterialTheme.colorScheme.error,
                ),
            ) {
                Text(stringResource(R.string.device_remove))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.cancel))
            }
        },
    )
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
