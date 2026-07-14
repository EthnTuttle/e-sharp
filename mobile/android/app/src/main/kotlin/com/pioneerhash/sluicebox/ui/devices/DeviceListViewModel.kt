package com.pioneerhash.sluicebox.ui.devices

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.sluicebox.daemon.EhashRustBridge
import com.pioneerhash.sluicebox.daemon.MintStore
import com.pioneerhash.sluicebox.discovery.BitaxeDiscoveryService
import com.pioneerhash.sluicebox.discovery.DeviceStore
import com.pioneerhash.sluicebox.model.BitaxeDevice
import com.pioneerhash.sluicebox.network.BitaxeApiClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class DeviceListUiState(
    val devices: List<BitaxeDevice> = emptyList(),
    val isScanning: Boolean = false,
    val error: String? = null,
    val warningMessage: String? = null,
)

class DeviceListViewModel(application: Application) : AndroidViewModel(application) {

    private val apiClient = BitaxeApiClient()
    private val deviceStore = DeviceStore(application.applicationContext)
    private val mintStore = MintStore(application.applicationContext)

    private val discoveryService = BitaxeDiscoveryService(
        context = application.applicationContext,
        scope = viewModelScope,
        apiClient = apiClient,
    )

    private var autoStopJob: Job? = null
    private var earningSilenceJob: Job? = null

    /** Sats snapshot taken when the first device was discovered this session. */
    private var initialSats: Long? = null
    private var initialSatsTimestamp: Long? = null

    private val _uiState = MutableStateFlow(DeviceListUiState())
    val uiState: StateFlow<DeviceListUiState> = _uiState.asStateFlow()

    companion object {
        private const val EARNING_SILENCE_THRESHOLD_MS = 5 * 60 * 1000L // 5 minutes
    }

    init {
        // Collect discovered devices into UI state, persist them, and track addedAt
        viewModelScope.launch {
            discoveryService.devices.collect { devices ->
                val now = System.currentTimeMillis()
                // Merge labels and addedAt from store
                val stored = deviceStore.getDevices().associateBy { it.ip }
                val merged = devices.map { device ->
                    val existing = stored[device.ip]
                    device.copy(
                        label = existing?.label ?: device.label,
                        addedAt = existing?.addedAt ?: now,
                    )
                }
                // Persist
                if (merged.isNotEmpty()) {
                    deviceStore.saveDevices(merged)
                }
                _uiState.update { state ->
                    state.copy(
                        devices = merged,
                        error = if (merged.isEmpty() && !state.isScanning) state.error else null,
                    )
                }
                // Kick off earning silence detection when first device appears
                if (merged.isNotEmpty() && initialSats == null) {
                    captureInitialSats()
                }
            }
        }
    }

    fun startScan() {
        _uiState.update { it.copy(isScanning = true, error = null) }
        discoveryService.startDiscovery()
        autoStopJob?.cancel()
        autoStopJob = viewModelScope.launch {
            kotlinx.coroutines.delay(15_000)
            if (_uiState.value.isScanning) {
                stopScan()
                if (_uiState.value.devices.isEmpty()) {
                    _uiState.update { it.copy(error = "no_devices_found") }
                }
            }
        }
    }

    fun stopScan() {
        autoStopJob?.cancel()
        discoveryService.stopDiscovery()
        _uiState.update { it.copy(isScanning = false) }
    }

    fun refresh() {
        stopScan()
        _uiState.update { it.copy(warningMessage = null) }
        initialSats = null
        initialSatsTimestamp = null
        earningSilenceJob?.cancel()
        startScan()
    }

    fun addManualDevice(ip: String) {
        _uiState.update { it.copy(isScanning = true, error = null) }
        discoveryService.probeDevice(ip)
        // Give it a few seconds then stop the scanning indicator
        viewModelScope.launch {
            kotlinx.coroutines.delay(6_000)
            _uiState.update { state ->
                state.copy(
                    isScanning = false,
                    error = if (state.devices.none { it.ip == ip }) "device_unreachable" else null,
                )
            }
        }
    }

    fun updateDeviceLabel(ip: String, label: String?) {
        deviceStore.updateDeviceLabel(ip, label)
        // Update in-memory state
        _uiState.update { state ->
            state.copy(
                devices = state.devices.map { device ->
                    if (device.ip == ip) device.copy(label = label) else device
                }
            )
        }
    }

    fun removeDevice(ip: String) {
        deviceStore.removeDevice(ip)
        // Update in-memory state
        _uiState.update { state ->
            state.copy(devices = state.devices.filter { it.ip != ip })
        }
    }

    /**
     * Capture the initial sats balance and schedule a check after 5 minutes.
     */
    private fun captureInitialSats() {
        earningSilenceJob?.cancel()
        earningSilenceJob = viewModelScope.launch(Dispatchers.IO) {
            val mintNodeId = mintStore.mintNodeId ?: return@launch
            val balanceResult = EhashRustBridge.mintGetBalance(mintNodeId)
            val balance = balanceResult.getOrNull() ?: return@launch
            initialSats = balance.estimatedSats.toLong()
            initialSatsTimestamp = System.currentTimeMillis()

            // Wait 5 minutes then check
            delay(EARNING_SILENCE_THRESHOLD_MS)
            checkEarningSilence()
        }
    }

    /**
     * Check if sats have increased since initial capture.
     */
    private suspend fun checkEarningSilence() {
        val startSats = initialSats ?: return
        val mintNodeId = mintStore.mintNodeId ?: return
        // Only warn if devices are still reachable
        val currentDevices = _uiState.value.devices
        if (currentDevices.isEmpty()) return

        val balanceResult = EhashRustBridge.mintGetBalance(mintNodeId)
        val currentBalance = balanceResult.getOrNull()
        val currentSats = currentBalance?.estimatedSats?.toLong() ?: 0L

        if (currentSats <= startSats) {
            _uiState.update { it.copy(warningMessage = "earning_silence") }
        }
    }

    override fun onCleared() {
        super.onCleared()
        discoveryService.stopDiscovery()
        earningSilenceJob?.cancel()
    }
}
