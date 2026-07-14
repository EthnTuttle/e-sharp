package com.pioneerhash.sluicebox.ui.translator

import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.sluicebox.daemon.EhashRustBridge
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * Represents the Translator discovery / QR pairing state machine.
 */
sealed class TranslatorState {
    object Searching : TranslatorState()
    object NotFound : TranslatorState()
    object ScanningQr : TranslatorState()
    data class Found(val translatorIp: String, val translatorPort: Int, val nodeId: String) : TranslatorState()
    data class Error(val message: String) : TranslatorState()
}

class TranslatorSetupViewModel : ViewModel() {

    companion object {
        private const val TAG = "TranslatorSetup"
        private const val DISCOVERY_TIMEOUT_MS = 10_000L
        private const val DEFAULT_TRANSLATOR_PORT = 3333
    }

    private val _state = MutableStateFlow<TranslatorState>(TranslatorState.Searching)
    val state: StateFlow<TranslatorState> = _state.asStateFlow()

    private var discoveryJob: Job? = null

    /**
     * Start searching for the ehash Translator on the local network via mDNS.
     * Uses the UniFFI-bound Rust discovery function with a configurable timeout.
     */
    fun startDiscovery() {
        discoveryJob?.cancel()
        _state.value = TranslatorState.Searching
        discoveryJob = viewModelScope.launch(Dispatchers.IO) {
            val info = EhashRustBridge.discoverTranslator(DISCOVERY_TIMEOUT_MS)
            if (info != null) {
                _state.value = TranslatorState.Found(
                    translatorIp = info.sv1Host,
                    translatorPort = info.sv1Port.toInt(),
                    nodeId = info.nodeId,
                )
            } else {
                _state.value = TranslatorState.NotFound
            }
        }
    }

    /**
     * User tapped "Scan QR Code" — transition to QR scanning state.
     */
    fun startQrScan() {
        discoveryJob?.cancel()
        _state.value = TranslatorState.ScanningQr
    }

    /**
     * Called when QR scanner successfully decodes a barcode string.
     * Expected format: ehash://connect?ticket=<node_ticket>&pair=<token>
     */
    fun onQrScanned(rawValue: String) {
        viewModelScope.launch(Dispatchers.IO) {
            val result = parseEhashUri(rawValue)
            if (result != null) {
                _state.value = TranslatorState.Found(
                    translatorIp = result.first,
                    translatorPort = result.second,
                    nodeId = result.third,
                )
            } else {
                _state.value = TranslatorState.Error("Invalid QR code. Expected an ehash://connect URI.")
            }
        }
    }

    /**
     * Retry discovery from the beginning.
     */
    fun retry() {
        startDiscovery()
    }

    /**
     * Set a manually-entered translator address (for remote/hosted translators
     * not discoverable via mDNS).
     */
    fun setManualAddress(host: String, port: Int) {
        _state.value = TranslatorState.Found(
            translatorIp = host,
            translatorPort = port,
            nodeId = "",
        )
    }

    /**
     * Parse an ehash://connect QR code string via UniFFI Rust bindings.
     *
     * Delegates to EhashRustBridge.parseConnectQr() which handles the full
     * ehash://connect URI format, then decodes the embedded node ticket to
     * extract the real NodeId.
     *
     * Returns Triple(nodeId, port, nodeId) or null if parsing fails.
     */
    private fun parseEhashUri(raw: String): Triple<String, Int, String>? {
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
        return Triple(nodeId, DEFAULT_TRANSLATOR_PORT, nodeId)
    }
}
