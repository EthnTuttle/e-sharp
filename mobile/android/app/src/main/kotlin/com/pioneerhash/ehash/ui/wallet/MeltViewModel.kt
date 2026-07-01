package com.pioneerhash.ehash.ui.wallet

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.daemon.DaemonConnection
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.daemon.TokenBalance
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import java.util.concurrent.atomic.AtomicBoolean

/**
 * State machine for the melt flow.
 */
sealed class MeltState {
    object SelectTokens : MeltState()
    object EnterDestination : MeltState()
    data class Confirm(val amount: Long, val estimatedSats: Long, val destination: String) : MeltState()
    object Processing : MeltState()
    data class Success(val satAmount: Long, val preimage: String) : MeltState()
    data class Failed(val error: String) : MeltState()
}

/**
 * UI state for the melt screen.
 */
data class MeltUiState(
    val meltState: MeltState = MeltState.SelectTokens,
    val balance: TokenBalance? = null,
    val keysetId: String? = null,
    val selectedAmount: Long = 0L,
    val destination: String = "",
    val maxMeltable: Long = 0L,
)

class MeltViewModel(application: Application) : AndroidViewModel(application) {

    private val meltInProgress = AtomicBoolean(false)
    private val daemonStore = DaemonStore(application)

    private val _uiState = MutableStateFlow(MeltUiState())
    val uiState: StateFlow<MeltUiState> = _uiState.asStateFlow()

    private var connection: DaemonConnection? = null

    fun initialize(keysetId: String) {
        _uiState.update { it.copy(keysetId = keysetId) }
        viewModelScope.launch {
            val info = daemonStore.getDaemonInfo() ?: return@launch
            val conn = DaemonConnection(info.nodeId)
            conn.connect()
            connection = conn

            val result = conn.getTokenBalance()
            if (result.isSuccess) {
                val balance = result.getOrThrow()
                // Calculate max meltable: tokens in Melting state for this keyset
                val meltable = if (keysetId == "all") {
                    balance.tranches
                        .filter { it.keysetState == com.pioneerhash.ehash.daemon.KeysetState.Melting }
                        .sumOf { it.ehash }
                } else {
                    val trancheIndex = keysetId.toIntOrNull()
                    balance.tranches
                        .filter {
                            it.keysetState == com.pioneerhash.ehash.daemon.KeysetState.Melting &&
                                (trancheIndex == null || it.trancheIndex == trancheIndex)
                        }
                        .sumOf { it.ehash }
                }
                _uiState.update {
                    it.copy(
                        balance = balance,
                        maxMeltable = meltable,
                        selectedAmount = meltable, // Default to max
                    )
                }
            }
        }
    }

    fun setAmount(amount: Long) {
        _uiState.update {
            it.copy(selectedAmount = amount.coerceIn(0, it.maxMeltable))
        }
    }

    fun setDestination(destination: String) {
        _uiState.update { it.copy(destination = destination) }
    }

    fun proceedToDestination() {
        if (_uiState.value.selectedAmount <= 0) return
        _uiState.update { it.copy(meltState = MeltState.EnterDestination) }
    }

    fun proceedToConfirm() {
        val current = _uiState.value
        if (current.destination.isBlank()) return
        val estimatedSats = (current.selectedAmount * 0.2).toLong()
        _uiState.update {
            it.copy(
                meltState = MeltState.Confirm(
                    amount = current.selectedAmount,
                    estimatedSats = estimatedSats,
                    destination = current.destination,
                )
            )
        }
    }

    fun executeMelt() {
        if (!meltInProgress.compareAndSet(false, true)) return
        _uiState.update { it.copy(meltState = MeltState.Processing) }
        viewModelScope.launch {
            val conn = connection
            if (conn == null) {
                meltInProgress.set(false)
                _uiState.update { it.copy(meltState = MeltState.Failed("No connection")) }
                return@launch
            }

            val current = _uiState.value
            val result = conn.melt(
                amount = current.selectedAmount,
                keysetId = current.keysetId,
                bolt11 = current.destination,
            )

            if (result.isFailure) {
                meltInProgress.set(false)
                _uiState.update {
                    it.copy(
                        meltState = MeltState.Failed(
                            result.exceptionOrNull()?.message ?: "Melt failed"
                        )
                    )
                }
                return@launch
            }

            val meltResult = result.getOrThrow()
            when (meltResult.state) {
                "paid" -> {
                    meltInProgress.set(false)
                    _uiState.update {
                        it.copy(
                            meltState = MeltState.Success(
                                satAmount = meltResult.satAmount,
                                preimage = meltResult.paymentPreimage ?: "",
                            )
                        )
                    }
                }
                "pending" -> {
                    meltInProgress.set(false)
                    _uiState.update {
                        it.copy(
                            meltState = MeltState.Success(
                                satAmount = meltResult.satAmount,
                                preimage = meltResult.paymentPreimage ?: "(pending)",
                            )
                        )
                    }
                }
                else -> {
                    meltInProgress.set(false)
                    _uiState.update {
                        it.copy(meltState = MeltState.Failed("Payment failed"))
                    }
                }
            }
        }
    }

    fun goBack() {
        val currentState = _uiState.value.meltState
        _uiState.update {
            it.copy(
                meltState = when (currentState) {
                    is MeltState.EnterDestination -> MeltState.SelectTokens
                    is MeltState.Confirm -> MeltState.EnterDestination
                    else -> currentState
                }
            )
        }
    }

    fun reset() {
        _uiState.update {
            it.copy(
                meltState = MeltState.SelectTokens,
                selectedAmount = it.maxMeltable,
                destination = "",
            )
        }
    }

    override fun onCleared() {
        super.onCleared()
        runBlocking(Dispatchers.IO) {
            connection?.disconnect()
        }
    }
}
