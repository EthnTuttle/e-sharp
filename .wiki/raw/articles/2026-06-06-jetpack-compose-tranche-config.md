---
title: "Jetpack Compose Material 3 Patterns for Tranche Configuration"
source: https://developer.android.com/develop/ui/compose/components/slider
type: article
tags: [jetpack-compose, material3, android, slider, bottom-sheet, tranche-config, mobile]
ingested: 2026-06-06
quality: 4
confidence: high
summary: "Implementation patterns for difficulty-tranche configuration in Jetpack Compose: RangeSlider for two-thumb range selection, ModalBottomSheet for editing, LazyColumn with animateItem for tranche list, InputTransformation for validated numeric input, animateContentSize for expand/collapse cards."
---

# Jetpack Compose Material 3 Patterns for Tranche Configuration

## Component Stack

| Component | Purpose | Compose API |
|-----------|---------|-------------|
| Tranche range selection | Two-thumb difficulty bounds | `RangeSlider` |
| Edit form surface | Touch-optimized editing | `ModalBottomSheet` |
| Tranche list | Animated add/remove/reorder | `LazyColumn` + `animateItem()` |
| Numeric input | Validated difficulty/rate entry | `TextField` + `InputTransformation` |
| Expand/collapse | Card detail disclosure | `animateContentSize()` + `AnimatedVisibility` |
| Live validation | Cross-field consistency | `derivedStateOf()` |

## RangeSlider for Difficulty Bounds

```kotlin
@Composable
fun DifficultyRangeSlider(
    tranche: TrancheState,
    onRangeChange: (ClosedFloatingPointRange<Float>) -> Unit
) {
    RangeSlider(
        value = tranche.minDifficulty..tranche.maxDifficulty,
        onValueChange = onRangeChange,
        valueRange = 0f..48f,  // log2 scale (2^0 to 2^48)
        steps = 47,            // discrete steps at each power of 2
        colors = SliderDefaults.colors(
            activeTrackColor = tranche.color,
            inactiveTrackColor = MaterialTheme.colorScheme.surfaceVariant
        )
    )
}
```

Key points:
- `steps` parameter enables discrete snapping (perfect for power-of-2 difficulty tiers)
- `valueRange` sets bounds; use log2 scale for exponential difficulty
- Two thumbs with `RangeSlider` vs single thumb with `Slider`
- Colors per tranche for visual identity

## ModalBottomSheet for Editing

```kotlin
@Composable
fun TrancheEditSheet(
    tranche: TrancheState,
    onDismiss: () -> Unit,
    onSave: (TrancheState) -> Unit
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState
    ) {
        Column(modifier = Modifier.padding(24.dp)) {
            Text("Edit: ${tranche.name}", style = MaterialTheme.typography.titleLarge)
            Spacer(Modifier.height(16.dp))
            // Name field
            OutlinedTextField(value = tranche.name, onValueChange = { ... })
            // Difficulty range
            DifficultyRangeSlider(tranche, onRangeChange = { ... })
            // Payout multiplier stepper
            PayoutMultiplierStepper(tranche.payoutRate, onChange = { ... })
            // Save button anchored at bottom
            Button(onClick = { onSave(editedTranche) }) {
                Text("Save Changes")
            }
        }
    }
}
```

Key points:
- `skipPartiallyExpanded = true` for full-height edit form
- Swipe-down to dismiss (cancel) — matches natural gesture
- Content scrollable within sheet for long forms
- Bottom-anchored save button for thumb reach

## LazyColumn with Animated Items

```kotlin
@Composable
fun TrancheList(
    tranches: List<TrancheState>,
    onEdit: (TrancheState) -> Unit,
    onDelete: (TrancheState) -> Unit
) {
    LazyColumn {
        items(
            items = tranches,
            key = { it.id }
        ) { tranche ->
            TrancheCard(
                tranche = tranche,
                onEdit = { onEdit(tranche) },
                onDelete = { onDelete(tranche) },
                modifier = Modifier.animateItem()  // animate add/remove/reorder
            )
        }
    }
}
```

Key points:
- `key` parameter required for correct animation identity
- `animateItem()` handles insertion, removal, and reorder animations automatically
- `SwipeToDismissBox` can wrap cards for swipe-to-delete gesture

## Validated Numeric Input

```kotlin
@Composable
fun DifficultyInput(
    value: Long,
    onValueChange: (Long) -> Unit,
    label: String,
    min: Long,
    max: Long
) {
    var text by remember { mutableStateOf(value.toString()) }
    var isError by remember { mutableStateOf(false) }

    OutlinedTextField(
        value = text,
        onValueChange = { newText ->
            text = newText
            val parsed = newText.toLongOrNull()
            isError = parsed == null || parsed < min || parsed > max
            if (!isError && parsed != null) onValueChange(parsed)
        },
        label = { Text(label) },
        isError = isError,
        supportingText = if (isError) {
            { Text("Must be between $min and $max") }
        } else null,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        singleLine = true
    )
}
```

Key points:
- `keyboardType = KeyboardType.Number` shows numeric keyboard
- `supportingText` for inline error messaging (appears below field)
- `isError` state drives red border + error styling
- Validate on change (appropriate for numeric entry with clear bounds)

## Expandable Tranche Card

```kotlin
@Composable
fun TrancheCard(
    tranche: TrancheState,
    onEdit: () -> Unit,
    onDelete: () -> Unit,
    modifier: Modifier = Modifier
) {
    var expanded by remember { mutableStateOf(false) }

    ElevatedCard(
        modifier = modifier
            .fillMaxWidth()
            .animateContentSize()  // smooth height transition
    ) {
        // Always visible: name, range summary, payout
        Row(modifier = Modifier.clickable { expanded = !expanded }) {
            Canvas(Modifier.size(12.dp)) { drawCircle(tranche.color) }
            Text(tranche.name, style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.weight(1f))
            Text("${tranche.payoutRate}x")
            Icon(if (expanded) Icons.Default.ExpandLess else Icons.Default.ExpandMore)
        }
        Text("${tranche.minFormatted} – ${tranche.maxFormatted}")

        // Expanded detail
        AnimatedVisibility(visible = expanded) {
            Column {
                Text("Captures ~${tranche.hashratePct}% of network hashrate")
                Text("Active shares: ${tranche.shareCount}")
                Row {
                    OutlinedButton(onClick = onEdit) { Text("Edit") }
                    OutlinedButton(onClick = onDelete) { Text("Delete") }
                }
            }
        }
    }
}
```

Key points:
- `animateContentSize()` smoothly animates height changes
- `AnimatedVisibility` for enter/exit transitions on detail section
- Color dot for tranche identity (matches slider segment color)
- Expand on tap (full card is tap target, not just icon)

## State Management Pattern

```kotlin
class TrancheConfigViewModel : ViewModel() {
    private val _tranches = mutableStateListOf<TrancheState>()
    val tranches: List<TrancheState> get() = _tranches

    // Derived: cross-tranche validation
    val hasOverlaps: Boolean by derivedStateOf {
        tranches.zipWithNext().any { (a, b) -> a.maxDifficulty > b.minDifficulty }
    }

    val hasGaps: Boolean by derivedStateOf {
        tranches.zipWithNext().any { (a, b) -> a.maxDifficulty < b.minDifficulty }
    }

    val totalHashrateCoverage: Float by derivedStateOf {
        tranches.sumOf { it.hashratePct.toDouble() }.toFloat()
    }

    fun updateTranche(id: String, update: (TrancheState) -> TrancheState) {
        val idx = _tranches.indexOfFirst { it.id == id }
        if (idx >= 0) _tranches[idx] = update(_tranches[idx])
    }

    fun addTranche(tranche: TrancheState) { _tranches.add(tranche) }
    fun removeTranche(id: String) { _tranches.removeAll { it.id == id } }

    // Push to Rust core via UniFFI
    fun saveToCore() {
        viewModelScope.launch {
            ehashCore.updateTrancheConfig(tranches.toProtocol())
        }
    }
}
```

Key points:
- `mutableStateListOf` triggers recomposition on list mutations
- `derivedStateOf` for synchronous cross-tranche validation (overlaps, gaps)
- ViewModel holds edit state; save pushes to Rust core via UniFFI suspend fn
- Separation: Compose observes ViewModel state, ViewModel calls core

## UniFFI Bridge for Tranche Config

```kotlin
// Generated by UniFFI from ehash-mobile-core
suspend fun EhashSession.updateTrancheConfig(config: TrancheConfig): Result<Unit>
suspend fun EhashSession.getTrancheConfig(): TrancheConfig

data class TrancheConfig(
    val tranches: List<Tranche>
)

data class Tranche(
    val id: String,
    val name: String,
    val minDifficulty: ULong,
    val maxDifficulty: ULong,
    val payoutMultiplier: Float,
    val isActive: Boolean
)
```

## Compose Navigation for Tranche Screens

```
TrancheListScreen (cards + slider overview)
    ├── ModalBottomSheet (edit single tranche)
    ├── AlertDialog (confirm delete)
    └── SetupWizardScreen (NavHost with 4 steps)
         ├── TemplateSelection
         ├── BoundaryConfig
         ├── PayoutConfig
         └── ReviewConfirm
```
