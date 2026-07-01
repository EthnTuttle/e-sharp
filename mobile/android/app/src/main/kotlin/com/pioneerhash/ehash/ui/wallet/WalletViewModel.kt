package com.pioneerhash.ehash.ui.wallet

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.daemon.DaemonConnection
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.daemon.TokenBalance
import com.pioneerhash.ehash.daemon.TokenEvent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking

/**
 * UI state for the wallet screen.
 */
data class WalletUiState(
    val isLoading: Boolean = true,
    val balance: TokenBalance? = null,
    val recentEvents: List<TokenEvent> = emptyList(),
    val btcPriceUsd: Double = 105_000.0, // Hardcoded placeholder BTC/USD rate
    val error: String? = null,
)

class WalletViewModel(application: Application) : AndroidViewModel(application) {

    companion object {
        private const val REFRESH_INTERVAL_MS = 10_000L
        private const val MAX_RECENT_EVENTS = 20
    }

    private val daemonStore = DaemonStore(application)

    private val _uiState = MutableStateFlow(WalletUiState())
    val uiState: StateFlow<WalletUiState> = _uiState.asStateFlow()

    private var connection: DaemonConnection? = null
    private var refreshJob: Job? = null
    private var eventsJob: Job? = null

    init {
        connectAndSubscribe()
    }

    private fun connectAndSubscribe() {
        viewModelScope.launch {
            val info = daemonStore.getDaemonInfo()
            if (info == null) {
                _uiState.update { it.copy(isLoading = false, error = "No paired daemon") }
                return@launch
            }

            val conn = DaemonConnection(info.nodeId)
            val result = conn.connect()
            if (result.isFailure) {
                _uiState.update {
                    it.copy(
                        isLoading = false,
                        error = result.exceptionOrNull()?.message ?: "Connection failed",
                    )
                }
                return@launch
            }

            connection = conn
            startRefreshLoop()
            startTokenEventListener()
        }
    }

    private fun startRefreshLoop() {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            while (true) {
                fetchBalance()
                delay(REFRESH_INTERVAL_MS)
            }
        }
    }

    private suspend fun fetchBalance() {
        val conn = connection ?: return
        val result = conn.getTokenBalance()
        if (result.isSuccess) {
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = result.getOrThrow(),
                    error = null,
                )
            }
        } else {
            _uiState.update {
                it.copy(
                    isLoading = false,
                    error = result.exceptionOrNull()?.message ?: "Failed to fetch balance",
                )
            }
        }
    }

    private fun startTokenEventListener() {
        eventsJob?.cancel()
        eventsJob = viewModelScope.launch {
            val conn = connection ?: return@launch
            conn.tokenEvents()
                .catch { /* ignore stream errors */ }
                .collect { event ->
                    _uiState.update { state ->
                        val events = (listOf(event) + state.recentEvents)
                            .take(MAX_RECENT_EVENTS)
                        state.copy(recentEvents = events)
                    }
                }
        }
    }

    fun refresh() {
        viewModelScope.launch { fetchBalance() }
    }

    override fun onCleared() {
        super.onCleared()
        refreshJob?.cancel()
        eventsJob?.cancel()
        runBlocking(Dispatchers.IO) {
            connection?.disconnect()
        }
    }
}
