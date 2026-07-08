package com.pioneerhash.sluicebox.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

// ─── Forge Palette ─────────────────────────────────────────────────────────────

private val ForgeBgBase = Color(0xFF120F0D)
private val ForgeBgPanel = Color(0xFF181411)
private val ForgeBgCard = Color(0xFF201B16)
private val ForgeBgCardElevated = Color(0xFF28221C)
private val ForgeBgInput = Color(0xFF1A1612)

private val ForgeTextPrimary = Color(0xFFE1DCD7)
private val ForgeTextSecondary = Color(0xFFB4AFA8)
private val ForgeTextMuted = Color(0xFF78736E)

private val ForgeBorderSubtle = Color(0xFF322C26)
private val ForgeBorderDefault = Color(0xFF413930)

private val ForgeAccentPrimary = Color(0xFFCD9632)
private val ForgeAccentPrimaryContainer = Color(0xFF3D2E14)

private val ForgeError = Color(0xFFDC5050)
private val ForgeErrorContainer = Color(0xFF3D1A1A)
private val ForgeSuccess = Color(0xFF50C850)
private val ForgeWarning = Color(0xFFC8B43C)

// ─── Tier Colors (mirrors refiner-fire/src/colors.rs) ──────────────────────────

@Immutable
data class TierColors(
    val iron: Color = Color(0xFF8B5A3C),
    val bronze: Color = Color(0xFFCD9632),
    val silver: Color = Color(0xFFC0D2E1),
    val gold: Color = Color(0xFFFFD700),
    val platinum: Color = Color(0xFFC8DCF0),
    val ruby: Color = Color(0xFFDC143C),
    val firstfruit: Color = Color(0xFFFF8C00),
)

val LocalTierColors = staticCompositionLocalOf { TierColors() }

// ─── Dark Color Scheme ─────────────────────────────────────────────────────────

private val EhashDarkColorScheme = darkColorScheme(
    primary = ForgeAccentPrimary,
    onPrimary = Color(0xFF120F0D),
    primaryContainer = ForgeAccentPrimaryContainer,
    onPrimaryContainer = Color(0xFFE8D5A0),
    secondary = Color(0xFFA07850),
    onSecondary = Color(0xFF120F0D),
    secondaryContainer = Color(0xFF3A2C1E),
    onSecondaryContainer = Color(0xFFD4B898),
    tertiary = Color(0xFF8CAAD0),
    onTertiary = Color(0xFF0F1418),
    tertiaryContainer = Color(0xFF1E2A38),
    onTertiaryContainer = Color(0xFFB8D4F0),
    error = ForgeError,
    onError = Color(0xFF120F0D),
    errorContainer = ForgeErrorContainer,
    onErrorContainer = Color(0xFFF0A0A0),
    background = ForgeBgBase,
    onBackground = ForgeTextPrimary,
    surface = ForgeBgPanel,
    onSurface = ForgeTextPrimary,
    surfaceVariant = ForgeBgCard,
    onSurfaceVariant = ForgeTextSecondary,
    surfaceContainerLowest = ForgeBgBase,
    surfaceContainerLow = ForgeBgPanel,
    surfaceContainer = ForgeBgCard,
    surfaceContainerHigh = ForgeBgCardElevated,
    surfaceContainerHighest = Color(0xFF483E34),
    outline = ForgeBorderDefault,
    outlineVariant = ForgeBorderSubtle,
    inverseSurface = ForgeTextPrimary,
    inverseOnSurface = ForgeBgBase,
    inversePrimary = Color(0xFF6B4E1A),
    surfaceTint = ForgeAccentPrimary,
)

// ─── Semantic Colors Extension ─────────────────────────────────────────────────

@Immutable
data class EhashSemanticColors(
    val success: Color = ForgeSuccess,
    val warning: Color = ForgeWarning,
    val info: Color = Color(0xFF8CAADC),
    val inputBackground: Color = ForgeBgInput,
    val cardBackground: Color = ForgeBgCard,
    val elevatedCardBackground: Color = ForgeBgCardElevated,
)

val LocalEhashSemanticColors = staticCompositionLocalOf { EhashSemanticColors() }

// ─── Theme Composable ──────────────────────────────────────────────────────────

@Composable
fun EhashTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit
) {
    val colorScheme = if (darkTheme) {
        EhashDarkColorScheme
    } else {
        EhashDarkColorScheme // Dark-mode-first — always forge dark
    }

    MaterialTheme(
        colorScheme = colorScheme,
        content = content
    )
}
