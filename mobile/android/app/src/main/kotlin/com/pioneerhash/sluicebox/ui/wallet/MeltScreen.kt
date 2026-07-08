package com.pioneerhash.sluicebox.ui.wallet

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.sluicebox.R

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MeltScreen(
    keysetId: String,
    viewModel: MeltViewModel = viewModel(),
    onNavigateBack: () -> Unit = {},
    onNavigateToScanner: () -> Unit = {},
    onDone: () -> Unit = {},
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()

    LaunchedEffect(keysetId) {
        viewModel.initialize(keysetId)
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.melt_title)) },
                navigationIcon = {
                    IconButton(onClick = {
                        when (state.meltState) {
                            is MeltState.SelectTokens -> onNavigateBack()
                            is MeltState.Success, is MeltState.Failed -> onDone()
                            is MeltState.Processing -> {} // Don't allow back during processing
                            else -> viewModel.goBack()
                        }
                    }) {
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
                .padding(padding)
                .padding(horizontal = 16.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Spacer(modifier = Modifier.height(8.dp))

            when (val meltState = state.meltState) {
                is MeltState.SelectTokens -> SelectTokensStep(state, viewModel)
                is MeltState.EnterDestination -> EnterDestinationStep(state, viewModel, onNavigateToScanner)
                is MeltState.Confirm -> ConfirmStep(meltState, viewModel)
                is MeltState.Processing -> ProcessingStep()
                is MeltState.Success -> SuccessStep(meltState, onDone)
                is MeltState.Failed -> FailedStep(meltState, viewModel)
            }

            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}

@Composable
private fun SelectTokensStep(state: MeltUiState, viewModel: MeltViewModel) {
    Text(
        text = stringResource(R.string.melt_select_tokens_title),
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.SemiBold,
    )

    if (state.maxMeltable <= 0) {
        Card(
            colors = CardDefaults.cardColors(
                containerColor = MaterialTheme.colorScheme.surfaceVariant,
            ),
        ) {
            Text(
                text = stringResource(R.string.melt_no_meltable),
                modifier = Modifier.padding(16.dp),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    } else {
        Text(
            text = stringResource(R.string.melt_available, state.maxMeltable),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )

        OutlinedTextField(
            value = state.selectedAmount.toString(),
            onValueChange = { value ->
                value.toLongOrNull()?.let { viewModel.setAmount(it) }
            },
            label = { Text(stringResource(R.string.melt_amount_label)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            modifier = Modifier.fillMaxWidth(),
            supportingText = {
                Text(stringResource(R.string.melt_estimated_sats, (state.selectedAmount * 0.2).toLong()))
            },
        )

        Slider(
            value = state.selectedAmount.toFloat(),
            onValueChange = { viewModel.setAmount(it.toLong()) },
            valueRange = 0f..state.maxMeltable.toFloat(),
            modifier = Modifier.fillMaxWidth(),
        )

        Button(
            onClick = { viewModel.proceedToDestination() },
            modifier = Modifier.fillMaxWidth(),
            enabled = state.selectedAmount > 0,
        ) {
            Text(stringResource(R.string.melt_next))
        }
    }
}

@Composable
private fun EnterDestinationStep(state: MeltUiState, viewModel: MeltViewModel, onNavigateToScanner: () -> Unit = {}) {
    Text(
        text = stringResource(R.string.melt_destination_title),
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.SemiBold,
    )

    Text(
        text = stringResource(R.string.melt_destination_hint),
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )

    OutlinedTextField(
        value = state.destination,
        onValueChange = { viewModel.setDestination(it) },
        label = { Text(stringResource(R.string.melt_destination_label)) },
        modifier = Modifier.fillMaxWidth(),
        minLines = 3,
        maxLines = 5,
        placeholder = { Text(stringResource(R.string.melt_destination_placeholder)) },
        trailingIcon = {
            IconButton(onClick = onNavigateToScanner) {
                Icon(
                    Icons.Default.Search,
                    contentDescription = stringResource(R.string.melt_scan_invoice),
                )
            }
        },
    )

    Button(
        onClick = { viewModel.proceedToConfirm() },
        modifier = Modifier.fillMaxWidth(),
        enabled = state.destination.isNotBlank(),
    ) {
        Text(stringResource(R.string.melt_next))
    }
}

@Composable
private fun ConfirmStep(confirmState: MeltState.Confirm, viewModel: MeltViewModel) {
    Text(
        text = stringResource(R.string.melt_confirm_title),
        style = MaterialTheme.typography.titleMedium,
        fontWeight = FontWeight.SemiBold,
    )

    ElevatedCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = stringResource(R.string.melt_confirm_amount),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = stringResource(R.string.ehash_value, confirmState.amount),
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Medium,
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = stringResource(R.string.melt_confirm_receive),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = stringResource(R.string.sats_value, confirmState.estimatedSats),
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Bold,
                )
            }
            HorizontalDivider(modifier = Modifier.padding(vertical = 4.dp))
            Text(
                text = stringResource(R.string.melt_confirm_destination),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                text = confirmState.destination,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
                maxLines = 3,
            )
        }
    }

    Button(
        onClick = { viewModel.executeMelt() },
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(stringResource(R.string.melt_confirm_execute))
    }

    OutlinedButton(
        onClick = { viewModel.goBack() },
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(stringResource(R.string.back))
    }
}

@Composable
private fun ProcessingStep() {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 48.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            CircularProgressIndicator()
            Text(
                text = stringResource(R.string.melt_processing),
                style = MaterialTheme.typography.bodyLarge,
            )
            Text(
                text = stringResource(R.string.melt_processing_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Composable
private fun SuccessStep(successState: MeltState.Success, onDone: () -> Unit) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 32.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = stringResource(R.string.melt_success_title),
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.primary,
            )
            Text(
                text = stringResource(R.string.sats_value, successState.satAmount),
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = stringResource(R.string.melt_preimage_label),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                text = successState.preimage,
                style = MaterialTheme.typography.bodySmall,
                fontFamily = FontFamily.Monospace,
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 16.dp),
            )
            Spacer(modifier = Modifier.height(16.dp))
            Button(
                onClick = onDone,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.done))
            }
        }
    }
}

@Composable
private fun FailedStep(failedState: MeltState.Failed, viewModel: MeltViewModel) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 32.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = stringResource(R.string.melt_failed_title),
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.error,
            )
            Text(
                text = failedState.error,
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
            )
            Spacer(modifier = Modifier.height(16.dp))
            Button(
                onClick = { viewModel.reset() },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.melt_try_again))
            }
        }
    }
}
