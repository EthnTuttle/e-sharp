package com.pioneerhash.ehash.ui.devices

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.discovery.BitaxeDiscoveryService
import com.pioneerhash.ehash.model.BitaxeDevice
import com.pioneerhash.ehash.network.BitaxeApiClient
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class DeviceListUiState(
    val devices: List<BitaxeDevice> = emptyList(),
    val isScanning: Boolean = false,
    val error: String? = null,
)

class DeviceListViewModel(application: Application) : AndroidViewModel(application) {

    private val apiClient = BitaxeApiClient()

    private val discoveryService = BitaxeDiscoveryService(
        context = application.applicationContext,
        scope = viewModelScope,
        apiClient = apiClient,
    )

    private var autoStopJob: Job? = null

    private val _uiState = MutableStateFlow(DeviceListUiState())
    val uiState: StateFlow<DeviceListUiState> = _uiState.asStateFlow()

    init {
        // Collect discovered devices into UI state
        viewModelScope.launch {
            discoveryService.devices.collect { devices ->
                _uiState.update { state ->
                    state.copy(
                        devices = devices,
                        error = if (devices.isEmpty() && !state.isScanning) state.error else null,
                    )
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

    override fun onCleared() {
        super.onCleared()
        discoveryService.stopDiscovery()
    }
}
