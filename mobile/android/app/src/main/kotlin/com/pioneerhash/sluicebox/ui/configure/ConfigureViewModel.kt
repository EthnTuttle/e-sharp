package com.pioneerhash.sluicebox.ui.configure

import android.app.Application
import android.util.Log
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.sluicebox.crypto.HpubKeyManager
import com.pioneerhash.sluicebox.model.BitaxeDevice
import com.pioneerhash.sluicebox.network.BitaxeApiClient
import com.pioneerhash.sluicebox.network.WifiNetworkProvider
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * Per-device configuration status.
 */
enum class DeviceConfigStatus {
    Pending,
    Configuring,
    Restarting,
    Ready,
    Failed,
}

data class DeviceConfigState(
    val device: BitaxeDevice,
    val status: DeviceConfigStatus = DeviceConfigStatus.Pending,
    val errorMessage: String? = null,
)

data class ConfigureUiState(
    val devices: List<DeviceConfigState> = emptyList(),
    val isConfigureAllInProgress: Boolean = false,
)

class ConfigureViewModel(application: Application) : AndroidViewModel(application) {

    companion object {
        private const val TAG = "ConfigureVM"
        private const val POLL_INTERVAL_MS = 2_000L
        private const val MAX_POLL_ATTEMPTS = 15
    }

    private val wifiNetworkProvider = WifiNetworkProvider(application.applicationContext)
    private val apiClient = BitaxeApiClient(wifiNetworkProvider)
    private val hpub: String by lazy { HpubKeyManager(application.applicationContext).getOrCreateHpub() }

    private val _uiState = MutableStateFlow(ConfigureUiState())
    val uiState: StateFlow<ConfigureUiState> = _uiState.asStateFlow()

    private var translatorIp: String = ""
    private var translatorPort: Int = 3333

    /**
     * Initialize the ViewModel with Translator connection info and discovered devices.
     */
    fun initialize(ip: String, port: Int, devices: List<BitaxeDevice>) {
        translatorIp = ip
        translatorPort = port
        _uiState.value = ConfigureUiState(
            devices = devices.map { DeviceConfigState(device = it) }
        )
    }

    /**
     * Configure all devices concurrently using structured concurrency.
     */
    fun configureAll() {
        _uiState.update { it.copy(isConfigureAllInProgress = true) }
        viewModelScope.launch {
            val jobs = _uiState.value.devices.mapIndexed { index, deviceState ->
                launch {
                    configureDevice(index, deviceState.device)
                }
            }
            jobs.forEach { it.join() }
            _uiState.update { it.copy(isConfigureAllInProgress = false) }
        }
    }

    /**
     * Configure a single device by index.
     */
    fun configureSingle(index: Int) {
        val deviceState = _uiState.value.devices.getOrNull(index) ?: return
        viewModelScope.launch {
            configureDevice(index, deviceState.device)
        }
    }

    private suspend fun configureDevice(index: Int, device: BitaxeDevice) {
        updateDeviceStatus(index, DeviceConfigStatus.Configuring)

        // Step 1: Update stratum settings to point to our Translator
        val username = "$hpub.${device.hostname}"
        val settings = mapOf<String, Any>(
            "stratumURL" to translatorIp,
            "stratumPort" to translatorPort,
            "stratumUser" to username,
            "stratumPassword" to "x",
            "fallbackStratumURL" to translatorIp,
            "fallbackStratumPort" to translatorPort,
            "fallbackStratumUser" to username,
            "isUsingFallbackStratum" to false,
        )

        val updateResult = apiClient.updateSettings(device.ip, device.port, settings)
        if (updateResult.isFailure) {
            updateDeviceStatus(
                index,
                DeviceConfigStatus.Failed,
                errorMessage = "Failed to update settings: ${updateResult.exceptionOrNull()?.message}",
            )
            return
        }

        // Step 2: Restart the device
        updateDeviceStatus(index, DeviceConfigStatus.Restarting)
        val restartResult = apiClient.restart(device.ip, device.port)
        if (restartResult.isFailure) {
            updateDeviceStatus(
                index,
                DeviceConfigStatus.Failed,
                errorMessage = "Failed to restart: ${restartResult.exceptionOrNull()?.message}",
            )
            return
        }

        // Step 3: Poll until device comes back online
        val cameBack = pollUntilReady(device.ip, device.port)
        if (cameBack) {
            updateDeviceStatus(index, DeviceConfigStatus.Ready)
        } else {
            updateDeviceStatus(
                index,
                DeviceConfigStatus.Failed,
                errorMessage = "Device did not respond after restart (30s timeout).",
            )
        }
    }

    /**
     * Poll getSystemInfo every 2 seconds up to 15 attempts (30 seconds total).
     * Returns true if the device responds successfully.
     */
    private suspend fun pollUntilReady(ip: String, port: Int): Boolean {
        repeat(MAX_POLL_ATTEMPTS) { attempt ->
            delay(POLL_INTERVAL_MS)
            val result = apiClient.getSystemInfo(ip, port)
            if (result.isSuccess) {
                Log.d(TAG, "Device $ip responded after ${(attempt + 1) * 2}s")
                return true
            }
        }
        return false
    }

    private fun updateDeviceStatus(
        index: Int,
        status: DeviceConfigStatus,
        errorMessage: String? = null,
    ) {
        _uiState.update { currentState ->
            val devices = currentState.devices.toMutableList()
            if (index < devices.size) {
                devices[index] = devices[index].copy(
                    status = status,
                    errorMessage = errorMessage,
                )
            }
            currentState.copy(devices = devices)
        }
    }
}
