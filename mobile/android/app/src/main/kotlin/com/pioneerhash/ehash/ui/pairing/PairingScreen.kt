package com.pioneerhash.ehash.ui.pairing

import android.app.Application
import android.util.Log
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Search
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
import com.pioneerhash.ehash.daemon.EhashRustBridge
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * State machine for the daemon pairing flow.
 */
sealed class PairingState {
    object Idle : PairingState()
    data class ConfirmingMint(
        val mintName: String,
        val mintHealthy: Boolean,
        val mintVersion: String,
        val parsedNodeId: String,
        val parsedTicket: String,
        val parsedPairToken: String,
        val parsedMintNodeId: String?,
    ) : PairingState()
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
     * Expected ADR-3 format: ehash://connect?ticket=<node_ticket>&pair=<token>[&mint=<mint_node_id>]
     */
    fun onQrScanned(rawValue: String) {
        val parsed = parsePairingUri(rawValue)
        if (parsed == null) {
            _state.value = PairingState.Error("Invalid QR code. Expected an ehash://connect URI.")
            return
        }

        val (nodeId, ticket, pairToken, mintNodeId) = parsed

        // If mintNodeId is present, check mint health before connecting
        if (mintNodeId != null) {
            _state.value = PairingState.Connecting
            viewModelScope.launch {
                val healthResult = EhashRustBridge.mintHealthCheck(mintNodeId)
                if (healthResult.isSuccess) {
                    val health = healthResult.getOrThrow()
                    _state.value = PairingState.ConfirmingMint(
                        mintName = health.service,
                        mintHealthy = health.healthy,
                        mintVersion = health.version,
                        parsedNodeId = nodeId,
                        parsedTicket = ticket,
                        parsedPairToken = pairToken,
                        parsedMintNodeId = mintNodeId,
                    )
                } else {
                    // Health check failed — still show confirmation with unhealthy status
                    _state.value = PairingState.ConfirmingMint(
                        mintName = mintNodeId.take(8) + "...",
                        mintHealthy = false,
                        mintVersion = "unknown",
                        parsedNodeId = nodeId,
                        parsedTicket = ticket,
                        parsedPairToken = pairToken,
                        parsedMintNodeId = mintNodeId,
                    )
                }
            }
        } else {
            // No mintNodeId — skip confirmation, proceed directly (backward compat)
            proceedWithPairing(nodeId, pairToken, mintNodeId)
        }
    }

    /**
     * User confirmed mint — proceed with the pairing flow.
     */
    fun confirmMintAndConnect() {
        val current = _state.value as? PairingState.ConfirmingMint ?: return
        proceedWithPairing(current.parsedNodeId, current.parsedPairToken, current.parsedMintNodeId)
    }

    /**
     * Cancel mint confirmation — return to idle.
     */
    fun cancelMintConfirmation() {
        _state.value = PairingState.Idle
    }

    private fun proceedWithPairing(nodeId: String, pairToken: String, mintNodeId: String?) {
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

            val hpub = EhashRustBridge.generateHpub()
            val pairResult = connection.pair(pairToken, hpub)

            if (pairResult.isSuccess) {
                val ack = pairResult.getOrThrow()
                daemonStore.saveDaemonInfo(
                    DaemonInfo(
                        nodeId = ack.nodeId,
                        daemonName = ack.daemonName,
                        pairedAt = System.currentTimeMillis(),
                        hpub = hpub,
                        mintNodeId = mintNodeId,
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
     * Parse an ehash://connect QR code string via UniFFI Rust bindings.
     *
     * Delegates to EhashRustBridge.parseConnectQr() which handles the full
     * ehash://connect URI format per ADR-3, then decodes the embedded node ticket.
     *
     * Returns ParsedPairingInfo(nodeId, ticket, pairToken, mintNodeId) or null if parsing fails.
     */
    private fun parsePairingUri(raw: String): ParsedPairingInfo? {
        val parsed = EhashRustBridge.parseConnectQr(raw)
        if (parsed.isFailure) {
            Log.d(TAG, "QR parse failed: ${parsed.exceptionOrNull()?.message}")
            return null
        }
        val payload = parsed.getOrThrow()
        val decoded = EhashRustBridge.decodeNodeTicket(payload.nodeTicket)
        if (decoded.isFailure) {
            Log.d(TAG, "Ticket decode failed: ${decoded.exceptionOrNull()?.message}")
            return null
        }
        val nodeId = decoded.getOrThrow().nodeId
        return ParsedPairingInfo(nodeId, payload.nodeTicket, payload.pairToken, payload.mintNodeId)
    }
}

/**
 * Holds the parsed components from a pairing QR code.
 */
private data class ParsedPairingInfo(
    val nodeId: String,
    val ticket: String,
    val pairToken: String,
    val mintNodeId: String?,
)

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
                is PairingState.ConfirmingMint -> PairingConfirmMintContent(
                    mintName = currentState.mintName,
                    mintHealthy = currentState.mintHealthy,
                    mintVersion = currentState.mintVersion,
                    onConnect = { viewModel.confirmMintAndConnect() },
                    onCancel = { viewModel.cancelMintConfirmation() },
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
private fun PairingConfirmMintContent(
    mintName: String,
    mintHealthy: Boolean,
    mintVersion: String,
    onConnect: () -> Unit,
    onCancel: () -> Unit,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = stringResource(R.string.mint_confirm_title),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(24.dp))

        ElevatedCard(
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = stringResource(R.string.mint_confirm_name, mintName),
                    style = MaterialTheme.typography.bodyLarge,
                )
                Text(
                    text = if (mintHealthy) {
                        stringResource(R.string.mint_confirm_status_healthy)
                    } else {
                        stringResource(R.string.mint_confirm_status_unhealthy)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (mintHealthy) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.error
                    },
                )
                Text(
                    text = stringResource(R.string.mint_confirm_version, mintVersion),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        Spacer(modifier = Modifier.height(32.dp))

        Button(
            onClick = onConnect,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Text(stringResource(R.string.mint_confirm_connect))
        }
        Spacer(modifier = Modifier.height(12.dp))
        OutlinedButton(
            onClick = onCancel,
            modifier = Modifier.fillMaxWidth(0.8f),
        ) {
            Text(stringResource(R.string.mint_confirm_cancel))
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
                Icons.Default.Search,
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
                Icons.Default.Search,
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
