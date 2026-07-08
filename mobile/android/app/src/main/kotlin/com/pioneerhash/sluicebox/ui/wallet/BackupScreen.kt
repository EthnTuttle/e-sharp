package com.pioneerhash.sluicebox.ui.wallet

import android.view.WindowManager
import android.widget.Toast
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.pioneerhash.sluicebox.R
import kotlinx.coroutines.delay
import kotlin.random.Random

/**
 * Placeholder NUT-13 mnemonic words (12-word BIP39).
 * In production this would come from the daemon's wallet.
 */
private val PLACEHOLDER_MNEMONIC = listOf(
    "abandon", "ability", "able", "about",
    "above", "absent", "absorb", "abstract",
    "absurd", "abuse", "access", "accident",
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun BackupScreen(
    onNavigateBack: () -> Unit = {},
) {
    val view = LocalView.current
    val context = LocalContext.current
    val walletStore = remember { WalletStore(context) }

    var showWords by remember { mutableStateOf(false) }
    var showWarningDialog by remember { mutableStateOf(true) }
    var showVerification by remember { mutableStateOf(false) }
    var verificationSuccess by remember { mutableStateOf(false) }

    // Pick 4 random positions for verification challenge
    val challengePositions = remember {
        PLACEHOLDER_MNEMONIC.indices.toList().shuffled(Random).take(4).sorted()
    }
    // Track user inputs for the challenge blanks
    val challengeInputs = remember { mutableStateMapOf<Int, String>() }
    var verificationError by remember { mutableStateOf(false) }

    // Set FLAG_SECURE to prevent screenshots when words are visible
    DisposableEffect(showWords) {
        if (showWords) {
            val window = (view.context as? android.app.Activity)?.window
            window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            onDispose {
                window?.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
        } else {
            onDispose {}
        }
    }

    // Warning dialog
    if (showWarningDialog) {
        AlertDialog(
            onDismissRequest = { onNavigateBack() },
            title = { Text(stringResource(R.string.backup_warning_title)) },
            text = { Text(stringResource(R.string.backup_warning_body)) },
            confirmButton = {
                Button(onClick = {
                    showWarningDialog = false
                    showWords = true
                }) {
                    Text(stringResource(R.string.backup_warning_confirm))
                }
            },
            dismissButton = {
                OutlinedButton(onClick = { onNavigateBack() }) {
                    Text(stringResource(R.string.cancel))
                }
            },
        )
    }

    // Verification success dialog
    if (verificationSuccess) {
        AlertDialog(
            onDismissRequest = { onNavigateBack() },
            title = { Text(stringResource(R.string.backup_verify_success)) },
            confirmButton = {
                Button(onClick = { onNavigateBack() }) {
                    Text(stringResource(R.string.done))
                }
            },
        )
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.backup_title)) },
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
                .padding(padding)
                .padding(horizontal = 16.dp)
                .verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Spacer(modifier = Modifier.height(16.dp))

            if (showVerification) {
                // Verification screen
                Text(
                    text = stringResource(R.string.backup_verify_title),
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                )

                Text(
                    text = stringResource(R.string.backup_verify_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )

                Spacer(modifier = Modifier.height(8.dp))

                // Show word grid with blanks at challenge positions
                VerificationWordGrid(
                    words = PLACEHOLDER_MNEMONIC,
                    blankPositions = challengePositions,
                    inputs = challengeInputs,
                    onInputChange = { position, value ->
                        challengeInputs[position] = value
                        verificationError = false
                    },
                )

                if (verificationError) {
                    Card(
                        colors = CardDefaults.cardColors(
                            containerColor = MaterialTheme.colorScheme.errorContainer,
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = stringResource(R.string.backup_verify_failed),
                            modifier = Modifier.padding(12.dp),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onErrorContainer,
                            textAlign = TextAlign.Center,
                        )
                    }
                }

                Button(
                    onClick = {
                        val allCorrect = challengePositions.all { pos ->
                            challengeInputs[pos]?.trim()?.lowercase() ==
                                PLACEHOLDER_MNEMONIC[pos].lowercase()
                        }
                        if (allCorrect) {
                            walletStore.backupCompleted = true
                            verificationSuccess = true
                        } else {
                            verificationError = true
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                    enabled = challengePositions.all {
                        challengeInputs[it]?.isNotBlank() == true
                    },
                ) {
                    Text(stringResource(R.string.backup_verify_button))
                }
            } else {
                // Mnemonic display screen
                Text(
                    text = stringResource(R.string.backup_description),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )

                if (showWords) {
                    MnemonicWordGrid(words = PLACEHOLDER_MNEMONIC)

                    val clipboardManager = LocalClipboardManager.current
                    var copiedTimestamp by remember { mutableStateOf(0L) }

                    // Clear clipboard 60 seconds after copy
                    if (copiedTimestamp > 0L) {
                        LaunchedEffect(copiedTimestamp) {
                            delay(60_000L)
                            clipboardManager.setText(AnnotatedString(""))
                        }
                    }

                    OutlinedButton(
                        onClick = {
                            clipboardManager.setText(
                                AnnotatedString(PLACEHOLDER_MNEMONIC.joinToString(" "))
                            )
                            copiedTimestamp = System.currentTimeMillis()
                            Toast.makeText(
                                context,
                                context.getString(R.string.backup_copied_with_clear),
                                Toast.LENGTH_LONG,
                            ).show()
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.backup_copy_button))
                    }

                    Card(
                        colors = CardDefaults.cardColors(
                            containerColor = MaterialTheme.colorScheme.errorContainer,
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = stringResource(R.string.backup_secure_warning),
                            modifier = Modifier.padding(12.dp),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onErrorContainer,
                            textAlign = TextAlign.Center,
                        )
                    }

                    Spacer(modifier = Modifier.height(8.dp))

                    // Verify Backup button
                    Button(
                        onClick = { showVerification = true },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(stringResource(R.string.backup_verify_button))
                    }
                } else {
                    Text(
                        text = stringResource(R.string.backup_hidden),
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.padding(vertical = 48.dp),
                    )
                }
            }

            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}

@Composable
private fun VerificationWordGrid(
    words: List<String>,
    blankPositions: List<Int>,
    inputs: Map<Int, String>,
    onInputChange: (Int, String) -> Unit,
) {
    val columns = 4
    val rows = (words.size + columns - 1) / columns

    Column(
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        for (row in 0 until rows) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                for (col in 0 until columns) {
                    val index = row * columns + col
                    if (index < words.size) {
                        if (index in blankPositions) {
                            VerificationBlankCell(
                                index = index + 1,
                                value = inputs[index] ?: "",
                                onValueChange = { onInputChange(index, it) },
                                modifier = Modifier.weight(1f),
                            )
                        } else {
                            WordCell(
                                index = index + 1,
                                word = words[index],
                                modifier = Modifier.weight(1f),
                            )
                        }
                    } else {
                        Spacer(modifier = Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

@Composable
private fun VerificationBlankCell(
    index: Int,
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier
            .border(
                width = 2.dp,
                color = MaterialTheme.colorScheme.primary,
                shape = RoundedCornerShape(8.dp),
            ),
        shape = RoundedCornerShape(8.dp),
        color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.3f),
    ) {
        Column(
            modifier = Modifier.padding(4.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "$index",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.primary,
            )
            OutlinedTextField(
                value = value,
                onValueChange = onValueChange,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(36.dp),
                textStyle = MaterialTheme.typography.bodySmall.copy(
                    fontFamily = FontFamily.Monospace,
                ),
                singleLine = true,
                colors = OutlinedTextFieldDefaults.colors(
                    unfocusedBorderColor = MaterialTheme.colorScheme.primary.copy(alpha = 0.5f),
                ),
            )
        }
    }
}

@Composable
private fun MnemonicWordGrid(words: List<String>) {
    // 4 columns x 3 rows for 12 words
    val columns = 4
    val rows = (words.size + columns - 1) / columns

    Column(
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        for (row in 0 until rows) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                for (col in 0 until columns) {
                    val index = row * columns + col
                    if (index < words.size) {
                        WordCell(
                            index = index + 1,
                            word = words[index],
                            modifier = Modifier.weight(1f),
                        )
                    } else {
                        Spacer(modifier = Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

@Composable
private fun WordCell(
    index: Int,
    word: String,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier
            .border(
                width = 1.dp,
                color = MaterialTheme.colorScheme.outlineVariant,
                shape = RoundedCornerShape(8.dp),
            ),
        shape = RoundedCornerShape(8.dp),
        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f),
    ) {
        Column(
            modifier = Modifier.padding(8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "$index",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                text = word,
                style = MaterialTheme.typography.bodySmall,
                fontWeight = FontWeight.Medium,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}
