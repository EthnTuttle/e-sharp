package com.pioneerhash.sluicebox.ui.logviewer

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.sluicebox.R
import com.pioneerhash.sluicebox.daemon.LogLevel
import com.pioneerhash.sluicebox.daemon.LogLine
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LogViewerScreen(
    viewModel: LogViewerViewModel = viewModel(),
    onNavigateBack: () -> Unit,
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()

    // Auto-scroll to bottom when new logs arrive
    LaunchedEffect(state.logLines.size) {
        if (state.logLines.isNotEmpty()) {
            listState.animateScrollToItem(state.logLines.size - 1)
        }
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.logs_title)) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = stringResource(R.string.back),
                        )
                    }
                },
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
        ) {
            // Filter chips
            LogFilterChips(
                currentFilter = state.filter,
                onFilterSelected = { viewModel.setFilter(it) },
            )

            // Log lines
            LazyColumn(
                state = listState,
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 8.dp),
                contentPadding = PaddingValues(vertical = 8.dp),
            ) {
                items(state.logLines) { line ->
                    LogLineRow(line)
                }
            }
        }
    }
}

@Composable
private fun LogFilterChips(
    currentFilter: LogLevel?,
    onFilterSelected: (LogLevel?) -> Unit,
) {
    val scrollState = rememberScrollState()

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(scrollState)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        FilterChip(
            selected = currentFilter == null,
            onClick = { onFilterSelected(null) },
            label = { Text(stringResource(R.string.log_filter_all)) },
        )
        FilterChip(
            selected = currentFilter == LogLevel.Info,
            onClick = { onFilterSelected(LogLevel.Info) },
            label = { Text(stringResource(R.string.log_filter_info)) },
        )
        FilterChip(
            selected = currentFilter == LogLevel.Warn,
            onClick = { onFilterSelected(LogLevel.Warn) },
            label = { Text(stringResource(R.string.log_filter_warn)) },
        )
        FilterChip(
            selected = currentFilter == LogLevel.Error,
            onClick = { onFilterSelected(LogLevel.Error) },
            label = { Text(stringResource(R.string.log_filter_error)) },
        )
    }
}

@Composable
private fun LogLineRow(line: LogLine) {
    val timeFormat = remember { SimpleDateFormat("HH:mm:ss", Locale.getDefault()) }
    val timestamp = timeFormat.format(Date(line.timestamp))

    val levelColor = when (line.level) {
        LogLevel.Error -> MaterialTheme.colorScheme.error
        LogLevel.Warn -> MaterialTheme.colorScheme.tertiary
        LogLevel.Info -> MaterialTheme.colorScheme.onSurface
        LogLevel.Debug -> MaterialTheme.colorScheme.onSurfaceVariant
        LogLevel.Trace -> MaterialTheme.colorScheme.outline
    }

    val levelTag = when (line.level) {
        LogLevel.Error -> "ERR"
        LogLevel.Warn -> "WRN"
        LogLevel.Info -> "INF"
        LogLevel.Debug -> "DBG"
        LogLevel.Trace -> "TRC"
    }

    Text(
        text = "$timestamp [$levelTag] ${line.message}",
        fontFamily = FontFamily.Monospace,
        fontSize = 12.sp,
        color = levelColor,
        modifier = Modifier.padding(vertical = 2.dp),
    )
}
