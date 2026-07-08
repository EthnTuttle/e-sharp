package com.pioneerhash.sluicebox.ui.translator

import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.sluicebox.R

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TranslatorSetupScreen(
    viewModel: TranslatorSetupViewModel = viewModel(),
    onNavigateBack: () -> Unit,
    onNavigateToScanner: () -> Unit,
    onTranslatorFound: (ip: String, port: Int) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()

    LaunchedEffect(Unit) {
        viewModel.startDiscovery()
    }

    // When Translator is found, navigate to configure screen
    LaunchedEffect(state) {
        val currentState = state
        if (currentState is TranslatorState.Found) {
            onTranslatorFound(currentState.translatorIp, currentState.translatorPort)
        }
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.translator_setup_title)) },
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
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(24.dp),
            contentAlignment = Alignment.Center,
        ) {
            when (val currentState = state) {
                is TranslatorState.Searching -> SearchingContent()
                is TranslatorState.NotFound -> NotFoundContent(
                    onScanQr = onNavigateToScanner,
                    onRetry = { viewModel.retry() },
                    onManualConnect = { host, port -> viewModel.setManualAddress(host, port) },
                )
                is TranslatorState.ScanningQr -> {
                    // Handled by navigation to scanner screen
                }
                is TranslatorState.Found -> {
                    // Handled by LaunchedEffect above
                    FoundContent(
                        ip = currentState.translatorIp,
                        port = currentState.translatorPort,
                    )
                }
                is TranslatorState.Error -> ErrorContent(
                    message = currentState.message,
                    onRetry = { viewModel.retry() },
                    onScanQr = onNavigateToScanner,
                    onManualConnect = { host, port -> viewModel.setManualAddress(host, port) },
                )
            }
        }
    }
}

@Composable
private fun SearchingContent() {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        CircularProgressIndicator(
            modifier = Modifier.size(56.dp),
            strokeWidth = 4.dp,
        )
        Spacer(modifier = Modifier.height(24.dp))
        Text(
            text = stringResource(R.string.translator_searching),
            style = MaterialTheme.typography.bodyLarge,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.translator_searching_hint),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun NotFoundContent(
    onScanQr: () -> Unit,
    onRetry: () -> Unit,
    onManualConnect: (host: String, port: Int) -> Unit,
) {
    var manualHost by remember { mutableStateOf("") }
    var manualPort by remember { mutableStateOf("3333") }
    var showManualEntry by remember { mutableStateOf(false) }

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.translator_not_found),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(12.dp))
        Text(
            text = stringResource(R.string.translator_not_found_hint),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(32.dp))
        Button(
            onClick = onScanQr,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Icon(
                Icons.Default.Search,
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(stringResource(R.string.scan_qr_code))
        }
        Spacer(modifier = Modifier.height(16.dp))
        OutlinedButton(
            onClick = onRetry,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Icon(
                Icons.Default.Refresh,
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(stringResource(R.string.retry_search))
        }

        Spacer(modifier = Modifier.height(24.dp))
        HorizontalDivider(modifier = Modifier.fillMaxWidth(0.8f))
        Spacer(modifier = Modifier.height(16.dp))

        if (!showManualEntry) {
            TextButton(onClick = { showManualEntry = true }) {
                Text(stringResource(R.string.translator_enter_manually))
            }
        } else {
            Text(
                text = stringResource(R.string.translator_manual_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth(0.8f),
            )
            Spacer(modifier = Modifier.height(12.dp))
            OutlinedTextField(
                value = manualHost,
                onValueChange = { manualHost = it },
                label = { Text(stringResource(R.string.translator_host_label)) },
                placeholder = { Text("translator.example.com") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(0.8f),
            )
            Spacer(modifier = Modifier.height(8.dp))
            OutlinedTextField(
                value = manualPort,
                onValueChange = { manualPort = it.filter { c -> c.isDigit() } },
                label = { Text(stringResource(R.string.translator_port_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(0.8f),
            )
            Spacer(modifier = Modifier.height(12.dp))
            Button(
                onClick = {
                    val port = manualPort.toIntOrNull() ?: 3333
                    onManualConnect(manualHost.trim(), port)
                },
                enabled = manualHost.isNotBlank(),
                modifier = Modifier.fillMaxWidth(0.8f),
            ) {
                Text(stringResource(R.string.connect))
            }
        }
    }
}

@Composable
private fun FoundContent(ip: String, port: Int) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        CircularProgressIndicator()
        Spacer(modifier = Modifier.height(16.dp))
        Text(
            text = stringResource(R.string.translator_found),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.translator_found_detail, ip, port),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun ErrorContent(
    message: String,
    onRetry: () -> Unit,
    onScanQr: () -> Unit,
    onManualConnect: (host: String, port: Int) -> Unit,
) {
    var manualHost by remember { mutableStateOf("") }
    var manualPort by remember { mutableStateOf("3333") }
    var showManualEntry by remember { mutableStateOf(false) }

    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.translator_error),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.error,
        )
        Spacer(modifier = Modifier.height(12.dp))
        Text(
            text = message,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(32.dp))
        Button(
            onClick = onScanQr,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Icon(
                Icons.Default.Search,
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(stringResource(R.string.scan_qr_code))
        }
        Spacer(modifier = Modifier.height(16.dp))
        OutlinedButton(
            onClick = onRetry,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Icon(
                Icons.Default.Refresh,
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(stringResource(R.string.retry_search))
        }

        Spacer(modifier = Modifier.height(24.dp))
        HorizontalDivider(modifier = Modifier.fillMaxWidth(0.8f))
        Spacer(modifier = Modifier.height(16.dp))

        if (!showManualEntry) {
            TextButton(onClick = { showManualEntry = true }) {
                Text(stringResource(R.string.translator_enter_manually))
            }
        } else {
            OutlinedTextField(
                value = manualHost,
                onValueChange = { manualHost = it },
                label = { Text(stringResource(R.string.translator_host_label)) },
                placeholder = { Text("translator.example.com") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(0.8f),
            )
            Spacer(modifier = Modifier.height(8.dp))
            OutlinedTextField(
                value = manualPort,
                onValueChange = { manualPort = it.filter { c -> c.isDigit() } },
                label = { Text(stringResource(R.string.translator_port_label)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(0.8f),
            )
            Spacer(modifier = Modifier.height(12.dp))
            Button(
                onClick = {
                    val port = manualPort.toIntOrNull() ?: 3333
                    onManualConnect(manualHost.trim(), port)
                },
                enabled = manualHost.isNotBlank(),
                modifier = Modifier.fillMaxWidth(0.8f),
            ) {
                Text(stringResource(R.string.connect))
            }
        }
    }
}
