package com.pioneerhash.sluicebox.ui.devices

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.sluicebox.crypto.HpubKeyManager
import com.pioneerhash.sluicebox.model.BitaxeSystemInfo
import com.pioneerhash.sluicebox.network.BitaxeApiClient
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class BitaxeDetailUiState(
    val systemInfo: BitaxeSystemInfo? = null,
    val isLoading: Boolean = true,
    val error: String? = null,
    val isReachable: Boolean = true,
    val myHpub: String? = null,
    val isSaving: Boolean = false,
    val saveResult: String? = null,
    val restartResult: String? = null,
)

class BitaxeDetailViewModel(application: Application) : AndroidViewModel(application) {

    private val apiClient = BitaxeApiClient()
    private val myHpub: String by lazy { HpubKeyManager(application.applicationContext).getOrCreateHpub() }

    private val _uiState = MutableStateFlow(BitaxeDetailUiState())
    val uiState: StateFlow<BitaxeDetailUiState> = _uiState.asStateFlow()

    fun loadDevice(ip: String, port: Int) {
        _uiState.update { it.copy(isLoading = true, error = null) }
        viewModelScope.launch {
            val result = apiClient.getSystemInfo(ip, port)
            result.onSuccess { info ->
                _uiState.update {
                    it.copy(
                        systemInfo = info,
                        isLoading = false,
                        isReachable = true,
                        myHpub = myHpub,
                    )
                }
            }
            result.onFailure { e ->
                _uiState.update {
                    it.copy(
                        error = e.message,
                        isLoading = false,
                        isReachable = false,
                        myHpub = myHpub,
                    )
                }
            }
        }
    }

    fun saveSettings(ip: String, port: Int, settings: Map<String, Any>) {
        _uiState.update { it.copy(isSaving = true, saveResult = null) }
        viewModelScope.launch {
            val result = apiClient.updateSettings(ip, port, settings)
            result.onSuccess {
                // Restart after saving
                apiClient.restart(ip, port)
                _uiState.update { it.copy(isSaving = false, saveResult = "success") }
            }
            result.onFailure { e ->
                _uiState.update { it.copy(isSaving = false, saveResult = "error:${e.message}") }
            }
        }
    }

    fun restartDevice(ip: String, port: Int) {
        _uiState.update { it.copy(restartResult = null) }
        viewModelScope.launch {
            val result = apiClient.restart(ip, port)
            result.onSuccess {
                _uiState.update { it.copy(restartResult = "success") }
            }
            result.onFailure { e ->
                _uiState.update { it.copy(restartResult = "error:${e.message}") }
            }
        }
    }

    fun clearRestartResult() {
        _uiState.update { it.copy(restartResult = null) }
    }

    fun clearSaveResult() {
        _uiState.update { it.copy(saveResult = null) }
    }
}
