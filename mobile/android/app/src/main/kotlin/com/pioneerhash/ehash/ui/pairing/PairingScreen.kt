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
     * Expected ADR-3 format: ehash://connect?ticket=<node_ticket>&pair=<token>
     */
    fun onQrScanned(rawValue: String) {
        val parsed = parsePairingUri(rawValue)
        if (parsed == null) {
            _state.value = PairingState.Error("Invalid QR code. Expected an ehash://connect URI.")
            return
        }

        val (nodeId, _, pairToken) = parsed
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
     * Parse an ehash://connect URI per ADR-3.
     * Expected format: ehash://connect?ticket=<node_ticket>&pair=<token>
     *
     * Returns Triple(nodeId, ticket, pairToken) or null if parsing fails.
     */
    private fun parsePairingUri(raw: String): Triple<String, String, String>? {
        return try {
            val uri = Uri.parse(raw)
            if (uri.scheme != "ehash" || uri.host != "connect") {
                Log.d(TAG, "URI scheme/host mismatch: ${uri.scheme}://${uri.host}")
                return null
            }
            val ticket = uri.getQueryParameter("ticket")
            val pairToken = uri.getQueryParameter("pair")
            if (ticket.isNullOrBlank() || pairToken.isNullOrBlank()) {
                Log.d(TAG, "Missing ticket or pair parameter")
                return null
            }
            // TODO: Decode the Iroh NodeTicket to extract the real NodeId.
            // For now, use the first 16 chars of the ticket as a placeholder nodeId
            // (matching TranslatorSetupViewModel's approach).
            val nodeId = ticket.take(16)
            Triple(nodeId, ticket, pairToken)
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
