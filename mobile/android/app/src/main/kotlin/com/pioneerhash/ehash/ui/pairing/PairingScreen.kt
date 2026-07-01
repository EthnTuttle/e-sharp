package com.pioneerhash.ehash.ui.pairing

import android.app.Application
import android.net.Uri
import android.util.Log
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.ehash.R
import com.pioneerhash.ehash.daemon.DaemonConnection
import com.pioneerhash.ehash.daemon.DaemonInfo
import com.pioneerhash.ehash.daemon.DaemonStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * State machine for the daemon pairing flow.
 */
sealed class PairingState {
    object Idle : PairingState()
    object Connecting : PairingState()
    data class Paired(val daemonName: String) : PairingState()
    data class Error(val message: String) : PairingState()
}

class PairingViewModel(application: Application) : AndroidViewModel(application) {

    companion object {
        private const val TAG = "PairingVM"
    }

    private val daemonStore = DaemonStore(application)

    private val _state = MutableStateFlow<PairingState>(PairingState.Idle)
    val state: StateFlow<PairingState> = _state.asStateFlow()

    /**
     * Handle a scanned QR code payload for daemon pairing.
     * Expected format: ehash://pair?node_id=<id>&pair_token=<token>
     */
    fun onQrScanned(rawValue: String) {
        val parsed = parsePairingUri(rawValue)
        if (parsed == null) {
            _state.value = PairingState.Error("Invalid QR code. Expected an ehash://pair URI.")
            return
        }

        val (nodeId, pairToken) = parsed
        _state.value = PairingState.Connecting

        viewModelScope.launch {
            val connection = DaemonConnection(nodeId)
            val connectResult = connection.connect()

            if (connectResult.isFailure) {
                _state.value = PairingState.Error(
                    connectResult.exceptionOrNull()?.message ?: "Failed to connect"
                )
                return@launch
            }

            // TODO: Generate real hpub from device keystore
            val hpub = "stub_hpub_${System.currentTimeMillis()}"
            val pairResult = connection.pair(pairToken, hpub)

            if (pairResult.isSuccess) {
                val ack = pairResult.getOrThrow()
                daemonStore.saveDaemonInfo(
                    DaemonInfo(
                        nodeId = ack.nodeId,
                        daemonName = ack.daemonName,
                        pairedAt = System.currentTimeMillis(),
                        hpub = hpub,
                    )
                )
                _state.value = PairingState.Paired(ack.daemonName)
            } else {
                _state.value = PairingState.Error(
                    pairResult.exceptionOrNull()?.message ?: "Pairing failed"
                )
            }

            connection.disconnect()
        }
    }

    /**
     * Reset state to allow another scan attempt.
     */
    fun retry() {
        _state.value = PairingState.Idle
    }

    /**
     * Parse an ehash://pair URI.
     * Expected format: ehash://pair?node_id=<id>&pair_token=<token>
     * Returns Pair(nodeId, pairToken) or null if parsing fails.
     */
    private fun parsePairingUri(raw: String): Pair<String, String>? {
        return try {
            val uri = Uri.parse(raw)
            if (uri.scheme != "ehash" || uri.host != "pair") {
                Log.d(TAG, "URI scheme/host mismatch: ${uri.scheme}://${uri.host}")
                return null
            }
            val nodeId = uri.getQueryParameter("node_id")
            val pairToken = uri.getQueryParameter("pair_token")
            if (nodeId.isNullOrBlank() || pairToken.isNullOrBlank()) {
                Log.d(TAG, "Missing node_id or pair_token parameter")
                return null
            }
            Pair(nodeId, pairToken)
        } catch (e: Exception) {
            Log.d(TAG, "Failed to parse pairing URI: ${e.message}")
            null
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PairingScreen(
    viewModel: PairingViewModel = viewModel(),
    onNavigateToScanner: () -> Unit,
    onPaired: () -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()

    // Navigate to dashboard on successful pairing
    LaunchedEffect(state) {
        if (state is PairingState.Paired) {
            onPaired()
        }
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.pairing_title)) },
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
                is PairingState.Idle -> PairingIdleContent(
                    onScanQr = onNavigateToScanner,
                )
                is PairingState.Connecting -> PairingConnectingContent()
                is PairingState.Paired -> PairingSuccessContent(
                    daemonName = currentState.daemonName,
                )
                is PairingState.Error -> PairingErrorContent(
                    message = currentState.message,
                    onRetry = { viewModel.retry() },
                    onScanQr = onNavigateToScanner,
                )
            }
        }
    }
}

@Composable
private fun PairingIdleContent(onScanQr: () -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.pairing_prompt),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(12.dp))
        Text(
            text = stringResource(R.string.pairing_hint),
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
                Icons.Default.QrCodeScanner,
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(stringResource(R.string.scan_daemon_qr))
        }
    }
}

@Composable
private fun PairingConnectingContent() {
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
            text = stringResource(R.string.pairing_connecting),
            style = MaterialTheme.typography.bodyLarge,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun PairingSuccessContent(daemonName: String) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.pairing_success),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = stringResource(R.string.pairing_success_detail, daemonName),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun PairingErrorContent(
    message: String,
    onRetry: () -> Unit,
    onScanQr: () -> Unit,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.pairing_error),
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
                Icons.Default.QrCodeScanner,
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(stringResource(R.string.scan_daemon_qr))
        }
        Spacer(modifier = Modifier.height(16.dp))
        OutlinedButton(
            onClick = onRetry,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Text(stringResource(R.string.retry))
        }
    }
}
