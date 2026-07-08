package com.pioneerhash.sluicebox.ui.logviewer

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.sluicebox.daemon.DaemonConnection
import com.pioneerhash.sluicebox.daemon.DaemonStore
import com.pioneerhash.sluicebox.daemon.LogLevel
import com.pioneerhash.sluicebox.daemon.LogLine
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class LogViewerUiState(
    val logLines: List<LogLine> = emptyList(),
    val filter: LogLevel? = null,
)

class LogViewerViewModel(application: Application) : AndroidViewModel(application) {

    private val daemonStore = DaemonStore(application)

    private val _uiState = MutableStateFlow(LogViewerUiState())
    val uiState: StateFlow<LogViewerUiState> = _uiState.asStateFlow()

    private var streamJob: Job? = null
    private var connection: DaemonConnection? = null

    init {
        startLogStream()
    }

    /**
     * Connect to daemon and begin streaming logs.
     *
     * TODO: Replace with real StreamLogs RPC via UniFFI when available.
     */
    private fun startLogStream() {
        streamJob?.cancel()
        streamJob = viewModelScope.launch {
            val info = daemonStore.getDaemonInfo() ?: return@launch
            val conn = DaemonConnection(info.nodeId)
            conn.connect()
            connection = conn

            conn.streamLogs(filter = _uiState.value.filter).collect { line ->
                _uiState.update { state ->
                    state.copy(logLines = state.logLines + line)
                }
            }
        }
    }

    /**
     * Set the log level filter and restart the stream.
     */
    fun setFilter(level: LogLevel?) {
        _uiState.update { it.copy(filter = level, logLines = emptyList()) }
        startLogStream()
    }

    override fun onCleared() {
        super.onCleared()
        streamJob?.cancel()
    }
}
