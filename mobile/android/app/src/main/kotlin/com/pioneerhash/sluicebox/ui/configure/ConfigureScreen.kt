package com.pioneerhash.sluicebox.ui.configure

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.*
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
fun ConfigureScreen(
    translatorIp: String,
    translatorPort: Int,
    devices: List<BitaxeDevice>,
    viewModel: ConfigureViewModel = viewModel(),
    onNavigateBack: () -> Unit,
    onDone: () -> Unit,
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()

    LaunchedEffect(translatorIp, translatorPort) {
        viewModel.initialize(translatorIp, translatorPort, devices)
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.configure_title)) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = stringResource(R.string.back),
                        )
                    }
                }
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(horizontal = 16.dp),
        ) {
            // Header info
            ElevatedCard(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 8.dp),
            ) {
                Column(modifier = Modifier.padding(16.dp)) {
                    Text(
                        text = stringResource(R.string.configure_translator_info),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        text = stringResource(R.string.configure_translator_address, translatorIp, translatorPort),
                        style = MaterialTheme.typography.bodyLarge,
                    )
                }
            }

            // Configure All button
            Button(
                onClick = { viewModel.configureAll() },
                enabled = !uiState.isConfigureAllInProgress &&
                    uiState.devices.any { it.status == DeviceConfigStatus.Pending || it.status == DeviceConfigStatus.Failed },
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 8.dp),
            ) {
                if (uiState.isConfigureAllInProgress) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(18.dp),
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.onPrimary,
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                }
                Text(stringResource(R.string.configure_all))
            }

            // Device list
            LazyColumn(
                verticalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(vertical = 8.dp),
            ) {
                itemsIndexed(uiState.devices, key = { _, item -> item.device.ip }) { index, deviceState ->
                    DeviceConfigCard(
                        deviceState = deviceState,
                        onConfigure = { viewModel.configureSingle(index) },
                    )
                }
            }

            // Done button when all are configured
            val allDone = uiState.devices.isNotEmpty() &&
                uiState.devices.all { it.status == DeviceConfigStatus.Ready || it.status == DeviceConfigStatus.Failed }
            if (allDone) {
                Spacer(modifier = Modifier.weight(1f))
                Button(
                    onClick = onDone,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 16.dp),
                ) {
                    Text(stringResource(R.string.done))
                }
            }
        }
    }
}

@Composable
private fun DeviceConfigCard(
    deviceState: DeviceConfigState,
    onConfigure: () -> Unit,
) {
    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Device info
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = deviceState.device.hostname,
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = deviceState.device.ip,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (deviceState.errorMessage != null) {
                    Text(
                        text = deviceState.errorMessage,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Spacer(modifier = Modifier.width(12.dp))

            // Status indicator / action
            when (deviceState.status) {
                DeviceConfigStatus.Pending -> {
                    OutlinedButton(onClick = onConfigure) {
                        Text(stringResource(R.string.configure))
                    }
                }
                DeviceConfigStatus.Configuring -> {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            text = stringResource(R.string.status_configuring),
                            style = MaterialTheme.typography.labelMedium,
                        )
                    }
                }
                DeviceConfigStatus.Restarting -> {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(16.dp),
                            strokeWidth = 2.dp,
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            text = stringResource(R.string.status_restarting),
                            style = MaterialTheme.typography.labelMedium,
                        )
                    }
                }
                DeviceConfigStatus.Ready -> {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            Icons.Default.CheckCircle,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(20.dp),
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            text = stringResource(R.string.status_ready),
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                }
                DeviceConfigStatus.Failed -> {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            Icons.Default.Warning,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.error,
                            modifier = Modifier.size(20.dp),
                        )
                        Spacer(modifier = Modifier.width(4.dp))
                        TextButton(onClick = onConfigure) {
                            Text(
                                stringResource(R.string.retry),
                                color = MaterialTheme.colorScheme.error,
                            )
                        }
                    }
                }
            }
        }
    }
}
