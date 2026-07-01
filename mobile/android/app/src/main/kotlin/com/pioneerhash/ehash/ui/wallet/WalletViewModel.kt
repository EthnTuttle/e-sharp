package com.pioneerhash.ehash.ui.wallet

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.daemon.DaemonConnection
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.daemon.KeysetState
import com.pioneerhash.ehash.daemon.TokenBalance
import com.pioneerhash.ehash.daemon.TokenEvent
import com.pioneerhash.ehash.notifications.EhashNotificationManager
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
    private val walletStore = WalletStore(application)
    private val notificationManager = EhashNotificationManager(application)
    private val offlineCache = com.pioneerhash.ehash.daemon.OfflineCache(application)

    private val _uiState = MutableStateFlow(WalletUiState())
    val uiState: StateFlow<WalletUiState> = _uiState.asStateFlow()

    private var connection: DaemonConnection? = null
    private var refreshJob: Job? = null
    private var eventsJob: Job? = null

    /** Track keyset IDs (tranche indices) already auto-melted to prevent double-melt. */
    private val autoMeltedKeysets = mutableSetOf<Int>()

    /** Track keyset states already notified to avoid repeat notifications. */
    private val notifiedKeysetStates = mutableMapOf<Int, KeysetState>()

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
            val balance = result.getOrThrow()
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = balance,
                    error = null,
                )
            }
            // Cache balance for offline use
            offlineCache.cacheTokenBalance(balance)
            // Notify on keyset state transitions
            for (tranche in balance.tranches) {
                val previousState = notifiedKeysetStates[tranche.trancheIndex]
                if (previousState != null && previousState != tranche.keysetState) {
                    notificationManager.notifyKeysetStateChange(
                        keysetId = tranche.trancheIndex.toString(),
                        newState = tranche.keysetState,
                    )
                }
                notifiedKeysetStates[tranche.trancheIndex] = tranche.keysetState
            }
            checkAutoMelt(conn, balance)
        } else {
            // Fall back to cached balance when daemon is unreachable
            val cached = offlineCache.getCachedTokenBalance()
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = cached ?: it.balance,
                    error = result.exceptionOrNull()?.message ?: "Failed to fetch balance",
                )
            }
        }
    }

    /**
     * Check if any tranches are in Melting state and auto-melt is enabled.
     * Attempts melt for each melting tranche not already handled.
     */
    private suspend fun checkAutoMelt(conn: DaemonConnection, balance: TokenBalance) {
        if (!walletStore.autoMeltEnabled) return
        val bolt12Offer = walletStore.bolt12Offer
        if (bolt12Offer.isBlank()) return

        val meltingTranches = balance.tranches.filter {
            it.keysetState == KeysetState.Melting && it.trancheIndex !in autoMeltedKeysets
        }

        for (tranche in meltingTranches) {
            autoMeltedKeysets.add(tranche.trancheIndex)
            conn.melt(
                amount = tranche.ehash,
                keysetId = tranche.trancheIndex.toString(),
                bolt11 = bolt12Offer,
            )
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
                    notificationManager.notifyTokenReceived(
                        amount = event.ehashAmount,
                        trancheIndex = event.trancheIndex,
                    )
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
