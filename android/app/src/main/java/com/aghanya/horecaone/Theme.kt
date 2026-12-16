package com.aghanya.horecaone

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

// Setu design tokens (DESIGN.md, frozen 9 Dec 2026): soft iOS-style UI, one blue accent, status colours.
@Immutable
data class Tokens(
    val page: Color,
    val card: Color,
    val muted: Color,       // grey fill: inputs, chips, segmented track
    val text: Color,
    val sub: Color,         // labels, secondary text
    val line: Color,
    val accent: Color,
    val onAccent: Color,
    val success: Color,
    val warning: Color,
    val danger: Color,
    val dark: Boolean,
)

val Light = Tokens(
    page = Color(0xFFF5F5F7), card = Color.White, muted = Color(0xFFF0F0F2), text = Color(0xFF1D1D1F), sub = Color(0xFF6E6E73),
    line = Color(0x14000000), accent = Color(0xFF0071E3), onAccent = Color.White, success = Color(0xFF1A7F37), warning = Color(0xFFB25000),
    danger = Color(0xFFD70015), dark = false,
)
val Dark = Tokens(
    page = Color.Black, card = Color(0xFF1C1C1E), muted = Color(0xFF2C2C2E), text = Color(0xFFF5F5F7), sub = Color(0xFF98989D),
    line = Color(0x24FFFFFF), accent = Color(0xFF0A84FF), onAccent = Color.White, success = Color(0xFF30D158), warning = Color(0xFFFF9F0A),
    danger = Color(0xFFFF453A), dark = true,
)

/** iOS icon-tile colours. */
object Tile {
    val blue = Color(0xFF007AFF)
    val green = Color(0xFF34C759)
    val orange = Color(0xFFFF9500)
    val pink = Color(0xFFFF2D55)
    val purple = Color(0xFFAF52DE)
    val teal = Color(0xFF30B0C7)
    val indigo = Color(0xFF5856D6)
}

val LocalTokens = staticCompositionLocalOf { Light }
val T: Tokens @Composable get() = LocalTokens.current

@OptIn(ExperimentalTextApi::class)
private fun jakarta(w: Int) = Font(R.font.jakarta, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w)))

@OptIn(ExperimentalTextApi::class)
val Jakarta = FontFamily(jakarta(400), jakarta(500), jakarta(600), jakarta(700), jakarta(800))

private fun style(size: Int, w: Int, line: Int = (size * 1.3).toInt()) = TextStyle(fontFamily = Jakarta, fontSize = size.sp, fontWeight = FontWeight(w), lineHeight = line.sp)

@Composable
fun HoReCaTheme(content: @Composable () -> Unit) {
    val t = if (isSystemInDarkTheme()) Dark else Light
    val scheme = if (t.dark) darkColorScheme(primary = t.accent, background = t.page, surface = t.card, onSurface = t.text, onBackground = t.text, error = t.danger)
    else lightColorScheme(primary = t.accent, background = t.page, surface = t.card, onSurface = t.text, onBackground = t.text, error = t.danger)
    val type = Typography(
        displayLarge = style(52, 800, 56),   // hero number
        headlineLarge = style(30, 800, 36),  // page title (34 px on desktop; phone)
        titleLarge = style(20, 800),
        titleMedium = style(17, 700),
        bodyLarge = style(16, 500),
        bodyMedium = style(15, 500),
        bodySmall = style(13, 500),
        labelLarge = style(16, 700),
        labelMedium = style(13, 600),
        labelSmall = style(11, 700),
    )
    CompositionLocalProvider(LocalTokens provides t) {
        MaterialTheme(colorScheme = scheme, typography = type, content = content)
    }
}
