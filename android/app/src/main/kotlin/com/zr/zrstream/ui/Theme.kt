package com.zr.zrstream.ui

import android.animation.ValueAnimator
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import com.zr.zrstream.Look
import com.zr.zrstream.Mood
import com.zr.zrstream.R

/** The same names and colours as on the computer: on dark, on light. */
val ACCENTS = listOf(
    Triple("Ember", Color(0xFFFF8F5A), Color(0xFFC2491D)),
    Triple("Hibiscus", Color(0xFFF4647D), Color(0xFFD0304F)),
    Triple("Mango", Color(0xFFF6A83C), Color(0xFFA96200)),
    Triple("Pandan", Color(0xFF55C485), Color(0xFF1F7F4B)),
    Triple("Orchid", Color(0xFFB78CF5), Color(0xFF7A48CF)),
    Triple("Cobalt", Color(0xFF6C9BFF), Color(0xFF2B5FD9)),
    Triple("Lagoon", Color(0xFF35B6D1), Color(0xFF0F7F9B)),
)

/** The wallpaper's colours, on Android 12 and up. */
const val YOU = "You"

/** Colours with a meaning of their own. What goes out has the accent. */
@Immutable
data class Signs(val incoming: Color, val good: Color, val warn: Color, val dark: Boolean, val motion: Boolean)

val LocalSigns = staticCompositionLocalOf { Signs(Color.Cyan, Color.Green, Color.Yellow, true, true) }

private val Figtree = FontFamily(
    Font(R.font.figtree_regular, FontWeight.Normal), Font(R.font.figtree_medium, FontWeight.Medium),
    Font(R.font.figtree_semibold, FontWeight.SemiBold), Font(R.font.figtree_bold, FontWeight.Bold),
)

private val Type = Typography().run {
    Typography(
        displayLarge.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold), displayMedium.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold),
        displaySmall.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold), headlineLarge.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold),
        headlineMedium.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold), headlineSmall.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold),
        titleLarge.copy(fontFamily = Figtree, fontWeight = FontWeight.Bold), titleMedium.copy(fontFamily = Figtree, fontWeight = FontWeight.SemiBold),
        titleSmall.copy(fontFamily = Figtree, fontWeight = FontWeight.SemiBold), bodyLarge.copy(fontFamily = Figtree),
        bodyMedium.copy(fontFamily = Figtree), bodySmall.copy(fontFamily = Figtree),
        labelLarge.copy(fontFamily = Figtree, fontWeight = FontWeight.SemiBold), labelMedium.copy(fontFamily = Figtree, fontWeight = FontWeight.Medium),
        labelSmall.copy(fontFamily = Figtree, fontWeight = FontWeight.Medium),
    )
}

/** A whole scheme from one colour. */
fun schemeOf(accent: Color, dark: Boolean): ColorScheme {
    val base = if (dark) Color(0xFF0E0F12) else Color(0xFFF6F5F4)
    val far = if (dark) Color.White else Color.Black
    fun tint(c: Color, by: Float) = lerp(c, accent, by)
    val grey = lerp(accent, if (dark) Color(0xFFB9BDC8) else Color(0xFF5C606B), 0.6f)
    val on = if (accent.luminance() > 0.3f) Color(0xFF17181D) else Color.White
    val text = if (dark) Color(0xFFE6E7EC) else Color(0xFF1A1B20)
    val muted = if (dark) Color(0xFFA6A9B4) else Color(0xFF5F626C)
    val card = if (dark) Color(0xFF1B1D22) else Color.White
    val high = if (dark) Color(0xFF26282F) else Color(0xFFECEAE9)
    val box = tint(if (dark) base else Color.White, if (dark) 0.28f else 0.2f)
    val softBox = lerp(high, accent, if (dark) 0.12f else 0.1f)
    val s = if (dark) darkColorScheme() else lightColorScheme()
    return s.copy(
        primary = accent, onPrimary = on, primaryContainer = box, onPrimaryContainer = lerp(accent, far, 0.45f), inversePrimary = accent,
        secondary = grey, onSecondary = on, secondaryContainer = softBox, onSecondaryContainer = text,
        tertiary = incomingFor(accent, dark), onTertiary = if (dark) Color(0xFF17181D) else Color.White,
        tertiaryContainer = lerp(base, incomingFor(accent, dark), 0.25f), onTertiaryContainer = text,
        error = if (dark) Color(0xFFFF7A85) else Color(0xFFCF3044), onError = if (dark) Color(0xFF17181D) else Color.White,
        background = tint(base, 0.02f), onBackground = text, surface = tint(base, 0.02f), onSurface = text,
        surfaceVariant = high, onSurfaceVariant = muted, surfaceTint = accent,
        inverseSurface = text, inverseOnSurface = base, outline = lerp(muted, base, 0.4f), outlineVariant = lerp(muted, base, 0.72f),
        surfaceBright = card, surfaceDim = base,
        surfaceContainerLowest = if (dark) Color(0xFF0A0B0D) else Color.White, surfaceContainerLow = tint(card, 0.01f),
        surfaceContainer = tint(card, 0.02f), surfaceContainerHigh = tint(high, 0.02f), surfaceContainerHighest = tint(high, 0.06f),
    )
}

/** Always well away from the accent. */
private fun incomingFor(accent: Color, dark: Boolean): Color {
    val cool = accent.blue > accent.red
    return if (cool) (if (dark) Color(0xFFFFA36B) else Color(0xFFB84E16)) else (if (dark) Color(0xFF4ECBD6) else Color(0xFF0D7F8C))
}

/** Black where the screen can then be off, which saves power on most phones. */
private fun ColorScheme.black() = copy(
    background = Color.Black, surface = Color.Black, surfaceDim = Color.Black, surfaceContainerLowest = Color.Black,
    surfaceContainerLow = Color(0xFF101114), surfaceContainer = Color(0xFF131418), surfaceContainerHigh = Color(0xFF1D1F24),
)

@Composable
fun ZrTheme(look: Look, content: @Composable () -> Unit) {
    val dark = when (look.mood) {
        Mood.SYSTEM -> isSystemInDarkTheme()
        Mood.LIGHT -> false
        Mood.DARK, Mood.BLACK -> true
    }
    val context = LocalContext.current
    val scheme = remember(look.accent, look.mood, dark) {
        val s = if (look.accent == YOU && Build.VERSION.SDK_INT >= 31) {
            if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        } else {
            val a = ACCENTS.find { it.first == look.accent } ?: ACCENTS[0]
            schemeOf(if (dark) a.second else a.third, dark)
        }
        if (look.mood == Mood.BLACK) s.black() else s
    }
    // Whoever turned animations off in Android, or saves battery, gets none here either.
    val motion = look.motion && ValueAnimator.areAnimatorsEnabled()
    val signs = remember(scheme, motion) {
        Signs(
            incomingFor(scheme.primary, dark), if (dark) Color(0xFF4FC98A) else Color(0xFF1D8A55),
            if (dark) Color(0xFFF0B04A) else Color(0xFFA86600), dark, motion,
        )
    }
    CompositionLocalProvider(LocalSigns provides signs) {
        MaterialExpressiveTheme(
            colorScheme = scheme, typography = Type,
            motionScheme = if (motion) MotionScheme.expressive() else Still, content = content,
        )
    }
}
