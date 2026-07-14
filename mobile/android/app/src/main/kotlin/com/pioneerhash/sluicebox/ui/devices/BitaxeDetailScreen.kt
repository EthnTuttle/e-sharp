package com.pioneerhash.sluicebox.ui.devices

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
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
import com.pioneerhash.sluicebox.R
import com.pioneerhash.sluicebox.model.BitaxeSystemInfo

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BitaxeDetailScreen(
    ip: String,
    port: Int,
    onNavigateBack: () -> Unit,
    viewModel: BitaxeDetailViewModel = viewModel(),
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()

    LaunchedEffect(ip, port) {
        viewModel.loadDevice(ip, port)
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.bitaxe_detail_title)) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = stringResource(R.string.back),
                        )
                    }
                },
            )
        }
    ) { padding ->
        when {
            uiState.isLoading -> {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(padding),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator()
                }
            }
            uiState.error != null && uiState.systemInfo == null -> {
                // Unreachable with no prior data — show connection card only
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(padding)
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    ConnectionStatusCard(
                        info = null,
                        ip = ip,
                        port = port,
                        myHpub = uiState.myHpub,
                        isReachable = false,
                    )
                }
            }
            uiState.systemInfo != null -> {
                DetailContent(
                    ip = ip,
                    port = port,
                    info = uiState.systemInfo!!,
                    uiState = uiState,
                    viewModel = viewModel,
                    modifier = Modifier.padding(padding),
                )
            }
        }
    }
}

@Composable
private fun DetailContent(
    ip: String,
    port: Int,
    info: BitaxeSystemInfo,
    uiState: BitaxeDetailUiState,
    viewModel: BitaxeDetailViewModel,
    modifier: Modifier = Modifier,
) {
    var stratumUrl by remember { mutableStateOf(info.stratumUrl) }
    var stratumPort by remember { mutableStateOf(info.stratumPort.toString()) }
    var stratumUser by remember { mutableStateOf(info.stratumUser) }
    var frequency by remember { mutableStateOf(info.frequency.toString()) }
    var coreVoltage by remember { mutableStateOf(info.coreVoltage.toString()) }

    val snackbarHostState = remember { SnackbarHostState() }
    val restartSuccessMsg = stringResource(R.string.device_restart_success)
    val restartFailedMsg = stringResource(R.string.device_restart_failed)

    // Handle restart result as snackbar
    LaunchedEffect(uiState.restartResult) {
        when {
            uiState.restartResult == "success" -> {
                snackbarHostState.showSnackbar(restartSuccessMsg)
                viewModel.clearRestartResult()
            }
            uiState.restartResult?.startsWith("error:") == true -> {
                val error = uiState.restartResult!!.removePrefix("error:")
                snackbarHostState.showSnackbar(restartFailedMsg.replace("%1\$s", error))
                viewModel.clearRestartResult()
            }
        }
    }

    Box(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Connection status card (always first)
            ConnectionStatusCard(
                info = info,
                ip = ip,
                port = port,
                myHpub = uiState.myHpub,
                isReachable = uiState.isReachable,
            )

            // Live stats card
            LiveStatsCard(info = info)

            // Restart button (standalone)
            OutlinedButton(
                onClick = { viewModel.restartDevice(ip, port) },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.device_restart))
            }

            // Configuration section
            ConfigurationSection(
                stratumUrl = stratumUrl,
                onStratumUrlChange = { stratumUrl = it },
                stratumPort = stratumPort,
                onStratumPortChange = { stratumPort = it },
                stratumUser = stratumUser,
                onStratumUserChange = { stratumUser = it },
                frequency = frequency,
                onFrequencyChange = { frequency = it },
                coreVoltage = coreVoltage,
                onCoreVoltageChange = { coreVoltage = it },
                myHpub = uiState.myHpub,
            )

            // Save & Restart button
            Button(
                onClick = {
                    val settings = mutableMapOf<String, Any>(
                        "stratumURL" to stratumUrl,
                        "stratumPort" to (stratumPort.toIntOrNull() ?: info.stratumPort),
                        "stratumUser" to stratumUser,
                        "frequency" to (frequency.toIntOrNull() ?: info.frequency),
                        "coreVoltage" to (coreVoltage.toIntOrNull() ?: info.coreVoltage),
                    )
                    viewModel.saveSettings(ip, port, settings)
                },
                enabled = !uiState.isSaving,
                modifier = Modifier.fillMaxWidth(),
            ) {
                if (uiState.isSaving) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(16.dp),
                        strokeWidth = 2.dp,
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(stringResource(R.string.saving_settings))
                } else {
                    Text(stringResource(R.string.save_and_restart))
                }
            }

            // Save result feedback
            uiState.saveResult?.let { result ->
                val text = if (result == "success") {
                    stringResource(R.string.save_success)
                } else {
                    stringResource(R.string.save_failed, result.removePrefix("error:"))
                }
                val color = if (result == "success") {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.error
                }
                Text(
                    text = text,
                    style = MaterialTheme.typography.bodyMedium,
                    color = color,
                )
            }
        }

        SnackbarHost(
            hostState = snackbarHostState,
            modifier = Modifier.align(Alignment.BottomCenter),
        )
    }
}

@Composable
private fun LiveStatsCard(info: BitaxeSystemInfo) {
    ElevatedCard(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = info.hostname.ifBlank { "Bitaxe" },
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(12.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                StatItem(
                    label = stringResource(R.string.hashrate_label),
                    value = formatHashrateDetail(info.hashRate),
                )
                StatItem(
                    label = stringResource(R.string.temp_label),
                    value = stringResource(R.string.temp_value, info.temperature),
                )
                StatItem(
                    label = stringResource(R.string.power_label),
                    value = stringResource(R.string.power_value, info.power),
                )
            }

            Spacer(modifier = Modifier.height(8.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                StatItem(
                    label = stringResource(R.string.shares_label_detail),
                    value = "${info.sharesAccepted} / ${info.sharesRejected}",
                )
                StatItem(
                    label = stringResource(R.string.uptime_label),
                    value = formatUptimeShort(info.uptimeSeconds),
                )
                StatItem(
                    label = stringResource(R.string.fan_label),
                    value = "${info.fanRpm} rpm",
                )
            }
        }
    }
}

@Composable
private fun ConnectionStatusCard(
    info: BitaxeSystemInfo?,
    ip: String,
    port: Int,
    myHpub: String?,
    isReachable: Boolean,
) {
    ElevatedCard(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(
                text = stringResource(R.string.device_connection_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(12.dp))

            // Status row with colored dot
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(10.dp)
                        .clip(CircleShape)
                        .background(if (isReachable) Color(0xFF4CAF50) else Color(0xFFF44336)),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = if (isReachable) {
                        stringResource(R.string.device_connection_status_ok)
                    } else {
                        stringResource(R.string.device_connection_status_unreachable)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Medium,
                )
            }

            Spacer(modifier = Modifier.height(8.dp))

            // Address
            Text(
                text = stringResource(R.string.device_connection_ip, ip, port),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            // Uptime (only if reachable and info available)
            if (info != null && isReachable) {
                Text(
                    text = stringResource(R.string.uptime_value, formatUptimeShort(info.uptimeSeconds)),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            // Current pool
            if (info != null && info.stratumUrl.isNotBlank()) {
                Text(
                    text = stringResource(R.string.device_connection_pool, info.stratumUrl),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            // Mining status
            if (info != null && myHpub != null) {
                Spacer(modifier = Modifier.height(4.dp))
                val miningStatus = when {
                    info.stratumUser.startsWith(myHpub) ->
                        stringResource(R.string.device_connection_mining_for_you)
                    info.stratumUser.startsWith("hpub") ->
                        stringResource(R.string.device_connection_mining_other)
                    else -> stringResource(R.string.config_status_external)
                }
                Text(
                    text = miningStatus,
                    style = MaterialTheme.typography.bodySmall,
                    fontWeight = FontWeight.Medium,
                    color = if (info.stratumUser.startsWith(myHpub)) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
            }
        }
    }

    // Unreachable warning card
    if (!isReachable) {
        Card(
            modifier = Modifier.fillMaxWidth(),
            colors = CardDefaults.cardColors(
                containerColor = MaterialTheme.colorScheme.errorContainer,
            ),
        ) {
            Text(
                text = stringResource(R.string.device_connection_unreachable_hint),
                modifier = Modifier.padding(16.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onErrorContainer,
            )
        }
    }
}

@Composable
private fun StatItem(label: String, value: String) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun ConfigurationSection(
    stratumUrl: String,
    onStratumUrlChange: (String) -> Unit,
    stratumPort: String,
    onStratumPortChange: (String) -> Unit,
    stratumUser: String,
    onStratumUserChange: (String) -> Unit,
    frequency: String,
    onFrequencyChange: (String) -> Unit,
    coreVoltage: String,
    onCoreVoltageChange: (String) -> Unit,
    myHpub: String?,
) {
    ElevatedCard(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            OutlinedTextField(
                value = stratumUrl,
                onValueChange = onStratumUrlChange,
                label = { Text(stringResource(R.string.stratum_url_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = stratumPort,
                onValueChange = onStratumPortChange,
                label = { Text(stringResource(R.string.stratum_port_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = stratumUser,
                onValueChange = onStratumUserChange,
                label = { Text(stringResource(R.string.stratum_user_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            if (myHpub != null) {
                TextButton(
                    onClick = { onStratumUserChange(myHpub) },
                ) {
                    Text(stringResource(R.string.use_my_hpub))
                }
            }
            OutlinedTextField(
                value = frequency,
                onValueChange = onFrequencyChange,
                label = { Text(stringResource(R.string.frequency_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = coreVoltage,
                onValueChange = onCoreVoltageChange,
                label = { Text(stringResource(R.string.core_voltage_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

private fun formatHashrateDetail(ghPerSec: Double): String {
    return when {
        ghPerSec >= 1000.0 -> String.format("%.1f TH/s", ghPerSec / 1000.0)
        ghPerSec >= 1.0 -> String.format("%.1f GH/s", ghPerSec)
        else -> String.format("%.0f MH/s", ghPerSec * 1000.0)
    }
}

private fun formatUptimeShort(seconds: Long): String {
    val days = seconds / 86_400
    val hours = (seconds % 86_400) / 3_600
    val minutes = (seconds % 3_600) / 60
    return buildString {
        if (days > 0) append("${days}d ")
        if (hours > 0) append("${hours}h ")
        append("${minutes}m")
    }.trim()
}
