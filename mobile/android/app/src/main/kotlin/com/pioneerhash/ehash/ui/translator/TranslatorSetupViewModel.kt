package com.pioneerhash.ehash.ui.translator

import android.net.Uri
import android.util.Log
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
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
        private const val DEFAULT_TRANSLATOR_PORT = 34255
    }

    private val _state = MutableStateFlow<TranslatorState>(TranslatorState.Searching)
    val state: StateFlow<TranslatorState> = _state.asStateFlow()

    private var discoveryJob: Job? = null

    /**
     * Start searching for the ehash Translator on the local network.
     *
     * TODO: Replace this simulated delay with actual Iroh mDNS discovery via
     * ehash-mobile-core UniFFI bindings. The real implementation will use
     * iroh_net::discovery::mdns to find the Translator's NodeId and derive
     * the connection endpoint.
     */
    fun startDiscovery() {
        discoveryJob?.cancel()
        _state.value = TranslatorState.Searching
        discoveryJob = viewModelScope.launch {
            delay(DISCOVERY_TIMEOUT_MS)
            // Simulated: Translator not found after timeout
            _state.value = TranslatorState.NotFound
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

    /**
     * Retry discovery from the beginning.
     */
    fun retry() {
        startDiscovery()
    }

    /**
     * Parse an ehash://connect URI.
     *
     * Expected format: ehash://connect?ticket=<node_ticket>&pair=<token>
     *
     * The node_ticket encodes the Translator's connection info. For now we extract
     * a placeholder IP/port from it. In production the Iroh ticket contains the
     * NodeId + addressing info that the Rust layer will resolve.
     *
     * Returns Triple(ip, port, nodeId) or null if parsing fails.
     */
    private fun parseEhashUri(raw: String): Triple<String, Int, String>? {
        return try {
            val uri = Uri.parse(raw)
            if (uri.scheme != "ehash" || uri.host != "connect") {
                Log.d(TAG, "URI scheme/host mismatch")
                return null
            }
            val ticket = uri.getQueryParameter("ticket")
            if (ticket.isNullOrBlank()) {
                Log.d(TAG, "Missing ticket parameter")
                return null
            }
            // pair token is captured but NOT logged for security
            val pair = uri.getQueryParameter("pair")
            if (pair.isNullOrBlank()) {
                Log.d(TAG, "Missing pair parameter")
                return null
            }

            // TODO: In production, decode the Iroh node ticket to extract the actual
            // NodeId and relay/direct addresses. For now, we treat the ticket as a
            // simple base64-encoded placeholder and use a default local address.
            // The Rust UniFFI binding `ehash_core::decode_ticket(ticket)` will return
            // the resolved IP, port, and NodeId.
            val nodeId = ticket.take(16) // placeholder: first 16 chars as nodeId
            Triple("192.168.1.1", DEFAULT_TRANSLATOR_PORT, nodeId)
        } catch (e: Exception) {
            Log.d(TAG, "Failed to parse QR URI: ${e.message}")
            null
        }
    }
}
