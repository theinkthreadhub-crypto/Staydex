package com.aghanya.horecaone

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.NumberFormat
import java.util.Locale

// The Setu kit for Android: the same cards, pill buttons, chips, segmented controls and icon tiles as the desktop.

private val inrWhole = NumberFormat.getNumberInstance(Locale("en", "IN")).apply { maximumFractionDigits = 0 }
private val inrPaise = NumberFormat.getNumberInstance(Locale("en", "IN")).apply { maximumFractionDigits = 2; minimumFractionDigits = 2 }

/** Paise → "₹1,23,456" (Indian grouping; paise only when there are some). */
fun inr(paise: Long): String {
    val a = kotlin.math.abs(paise)
    return (if (paise < 0) "−₹" else "₹") + (if (a % 100 == 0L) inrWhole.format(a / 100) else inrPaise.format(a / 100.0))
}

fun plural(n: Long, one: String, many: String = one + "s") = "$n ${if (n == 1L) one else many}"

/** "2026-12-16T15:36:..." → "16 Dec, 3:36 PM" */
fun whenText(iso: String): String = runCatching {
    java.time.LocalDateTime.parse(iso.take(19)).format(java.time.format.DateTimeFormatter.ofPattern("d MMM yyyy, h:mm a", Locale.ENGLISH))
}.getOrDefault(iso.take(16).replace('T', ' '))
fun inr(paise: Int) = inr(paise.toLong())

val CardShape = RoundedCornerShape(24.dp)
val Pill = RoundedCornerShape(50)

@Composable
fun SCard(modifier: Modifier = Modifier, onClick: (() -> Unit)? = null, padding: Dp = 18.dp, content: @Composable ColumnScope.() -> Unit) {
    val src = remember { MutableInteractionSource() }
    val pressed by src.collectIsPressedAsState()
    Column(
        modifier
            .fillMaxWidth()
            .scale(if (pressed) 0.985f else 1f)
            .shadow(if (T.dark) 0.dp else 6.dp, CardShape, ambientColor = Color(0x14000000), spotColor = Color(0x1F000000))
            .clip(CardShape)
            .background(T.card)
            .then(if (onClick != null) Modifier.clickable(src, null) { onClick() } else Modifier)
            .padding(padding),
        content = content,
    )
}

enum class Btn { Primary, Secondary, Ghost, Danger, Success }

@Composable
fun PillButton(
    text: String,
    modifier: Modifier = Modifier,
    kind: Btn = Btn.Primary,
    icon: ImageVector? = null,
    enabled: Boolean = true,
    busy: Boolean = false,
    height: Dp = 52.dp,
    onClick: () -> Unit,
) {
    val haptic = LocalHapticFeedback.current
    val src = remember { MutableInteractionSource() }
    val pressed by src.collectIsPressedAsState()
    val (bg, fg) = when (kind) {
        Btn.Primary -> T.accent to T.onAccent
        Btn.Success -> T.success to Color.White
        Btn.Danger -> T.danger to Color.White
        Btn.Secondary -> T.muted to T.text
        Btn.Ghost -> Color.Transparent to T.accent
    }
    Row(
        modifier
            .height(height)
            .scale(if (pressed) 0.97f else 1f)
            .alpha(if (enabled) 1f else 0.4f)
            .clip(Pill)
            .background(bg)
            .clickable(src, null, enabled = enabled && !busy) { haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove); onClick() }
            .padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (busy) CircularProgressIndicator(Modifier.size(20.dp), color = fg, strokeWidth = 2.dp)
        else {
            if (icon != null) { Icon(icon, null, tint = fg, modifier = Modifier.size(20.dp)); Spacer(Modifier.width(8.dp)) }
            Text(text, color = fg, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
fun Chip(text: String, on: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val bg by animateColorAsState(if (on) T.accent else T.card, label = "chip")
    Box(
        modifier
            .height(38.dp)
            .clip(Pill)
            .background(bg)
            .clickable { onClick() }
            .padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center,
    ) { Text(text, color = if (on) T.onAccent else T.text, style = MaterialTheme.typography.labelMedium, maxLines = 1) }
}

@Composable
fun <V> Segmented(options: List<Pair<V, String>>, value: V, modifier: Modifier = Modifier, onChange: (V) -> Unit) {
    Row(modifier.fillMaxWidth().clip(Pill).background(T.muted).padding(3.dp)) {
        options.forEach { (v, label) ->
            val on = v == value
            Box(
                Modifier
                    .weight(1f)
                    .height(36.dp)
                    .then(if (on) Modifier.shadow(2.dp, Pill) else Modifier)
                    .clip(Pill)
                    .background(if (on) T.card else Color.Transparent)
                    .clickable { onChange(v) },
                contentAlignment = Alignment.Center,
            ) { Text(label, style = MaterialTheme.typography.labelMedium, color = if (on) T.text else T.sub, maxLines = 1) }
        }
    }
}

@Composable
fun IconTile(icon: ImageVector, color: Color, size: Dp = 40.dp) {
    Box(Modifier.size(size).clip(RoundedCornerShape(12.dp)).background(color), contentAlignment = Alignment.Center) {
        Icon(icon, null, tint = Color.White, modifier = Modifier.size(size * 0.5f))
    }
}

enum class Tone { Neutral, Primary, Success, Warning, Danger }

@Composable
fun Badge(text: String, tone: Tone = Tone.Neutral) {
    val c = when (tone) {
        Tone.Neutral -> T.sub; Tone.Primary -> T.accent; Tone.Success -> T.success; Tone.Warning -> T.warning; Tone.Danger -> T.danger
    }
    Box(Modifier.clip(Pill).background(c.copy(alpha = 0.12f)).padding(horizontal = 10.dp, vertical = 4.dp)) {
        Text(text, color = c, style = MaterialTheme.typography.labelSmall)
    }
}

@Composable
fun Label(text: String, modifier: Modifier = Modifier) = Text(text, modifier, style = MaterialTheme.typography.labelMedium, color = T.sub)

@Composable
fun Field(
    value: String,
    onChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    keyboard: KeyboardType = KeyboardType.Text,
    secret: Boolean = false,
    big: Boolean = false,
    leading: ImageVector? = null,
    onDone: (() -> Unit)? = null,
) {
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    Row(
        modifier.fillMaxWidth().height(if (big) 58.dp else 50.dp).clip(RoundedCornerShape(16.dp)).background(T.muted).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) { Icon(leading, null, tint = T.sub, modifier = Modifier.size(20.dp)); Spacer(Modifier.width(10.dp)) }
        Box(Modifier.weight(1f)) {
            val ts = TextStyle(fontFamily = Jakarta, fontSize = if (big) 20.sp else 16.sp, fontWeight = if (big) FontWeight.Bold else FontWeight.Medium, color = T.text)
            if (value.isEmpty()) Text(placeholder, style = ts.copy(color = T.sub, fontWeight = FontWeight.Medium))
            BasicTextField(
                value, onChange, singleLine = true, textStyle = ts, cursorBrush = SolidColor(T.accent),
                keyboardOptions = KeyboardOptions(keyboardType = keyboard, imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { focus.clearFocus(); onDone?.invoke() }),
                visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

/** Page header: grey context line, big title, optional action on the right. */
@Composable
fun Header(title: String, sub: String = "", action: (@Composable RowScope.() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 8.dp), verticalAlignment = Alignment.Bottom) {
        Column(Modifier.weight(1f)) {
            if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.labelMedium, color = T.sub, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(title, style = MaterialTheme.typography.headlineLarge, color = T.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        action?.invoke(this)
    }
}

@Composable
fun RoundIcon(icon: ImageVector, desc: String, tint: Color = T.accent, onClick: () -> Unit) {
    Box(Modifier.size(42.dp).clip(CircleShape).background(T.card).clickable { onClick() }, contentAlignment = Alignment.Center) {
        Icon(icon, desc, tint = tint, modifier = Modifier.size(22.dp))
    }
}

@Composable
fun Empty(icon: ImageVector, title: String, text: String) {
    Column(Modifier.fillMaxWidth().padding(vertical = 48.dp, horizontal = 32.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        IconTile(icon, T.sub.copy(alpha = 0.5f), 56.dp)
        Spacer(Modifier.height(14.dp))
        Text(title, style = MaterialTheme.typography.titleMedium, color = T.text)
        Spacer(Modifier.height(4.dp))
        Text(text, style = MaterialTheme.typography.bodyMedium, color = T.sub, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
    }
}

@Composable
fun Loading() {
    Box(Modifier.fillMaxWidth().padding(64.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = T.accent, strokeWidth = 3.dp) }
}

/** A label-value row inside a card. */
@Composable
fun KV(k: String, v: String, bold: Boolean = false, color: Color = T.text) {
    Row(Modifier.fillMaxWidth().padding(vertical = 5.dp)) {
        Text(k, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium, color = T.sub)
        Text(v, style = if (bold) MaterialTheme.typography.titleMedium else MaterialTheme.typography.bodyMedium, color = color)
    }
}

val ScreenPad = PaddingValues(start = 16.dp, end = 16.dp, bottom = 120.dp)

@Composable
fun Divider() = Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(T.line))

@Composable
fun VegDot(veg: Boolean) {
    val c = if (veg) Color(0xFF1A7F37) else Color(0xFFD70015)
    Box(Modifier.size(14.dp).clip(RoundedCornerShape(3.dp)).background(c.copy(alpha = 0.15f)).padding(3.dp)) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(c))
    }
}
