package com.zr.zrstream.ui

import android.animation.ValueAnimator
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.Window
import android.view.WindowInsetsController
import androidx.activity.compose.LocalActivity
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.core.graphics.createBitmap
import androidx.core.view.WindowCompat
import com.zr.zrstream.Look
import com.zr.zrstream.Mood
import com.zr.zrstream.R
import kotlin.coroutines.resume
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull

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

/** What the greys lean towards: a card on dark, a card on light. As on the computer. */
val BASES = listOf(
    Triple("Slate", Color(0xFF212939), Color(0xFFFAFBFD)),
    Triple("Graphite", Color(0xFF262626), Color(0xFFFAFAFA)),
    Triple("Ink", Color(0xFF1B1D22), Color(0xFFFFFFFF)),
    Triple("Tide", Color(0xFF18303A), Color(0xFFF3FAFC)),
    Triple("Moss", Color(0xFF1E2D26), Color(0xFFF4FAF6)),
    Triple("Plum", Color(0xFF2C2339), Color(0xFFFAF6FD)),
    Triple("Cocoa", Color(0xFF312823), Color(0xFFFDF9F4)),
)

/** The usual one. */
const val INK = "Ink"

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
fun schemeOf(accent: Color, dark: Boolean, ground: String = INK): ColorScheme {
    val lean = BASES.find { it.first == ground && ground != INK }
    val base = when {
        lean == null -> if (dark) Color(0xFF0E0F12) else Color(0xFFF6F5F4)
        dark -> lerp(lean.second, Color.Black, 0.5f)
        // A little of the dark one: the light cards have next to no colour.
        else -> lerp(lean.third, lean.second, 0.06f)
    }
    val far = if (dark) Color.White else Color.Black
    fun tint(c: Color, by: Float) = lerp(c, accent, by)
    val grey = lerp(accent, if (dark) Color(0xFFB9BDC8) else Color(0xFF5C606B), 0.6f)
    val on = if (accent.luminance() > 0.3f) Color(0xFF17181D) else Color.White
    val text = if (dark) Color(0xFFE6E7EC) else Color(0xFF1A1B20)
    val muted = if (dark) Color(0xFFA6A9B4) else Color(0xFF5F626C)
    val card = lean?.let { if (dark) it.second else it.third } ?: if (dark) Color(0xFF1B1D22) else Color.White
    val high = when {
        lean == null -> if (dark) Color(0xFF26282F) else Color(0xFFECEAE9)
        dark -> lerp(card, Color.White, 0.06f)
        else -> lerp(card, lean.second, 0.09f)
    }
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
        surfaceContainerLowest = if (dark) lerp(base, Color.Black, 0.3f) else Color.White, surfaceContainerLow = tint(card, 0.01f),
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
    surfaceContainerLow = lerp(Color.Black, surfaceContainerLow, 0.6f), surfaceContainer = lerp(Color.Black, surfaceContainer, 0.7f),
    surfaceContainerHigh = lerp(Color.Black, surfaceContainerHigh, 0.76f),
)

/** These accents, on the greys of another scheme. */
private fun ColorScheme.on(o: ColorScheme) = copy(
    background = o.background, onBackground = o.onBackground, surface = o.surface, onSurface = o.onSurface,
    surfaceVariant = o.surfaceVariant, onSurfaceVariant = o.onSurfaceVariant, outline = o.outline, outlineVariant = o.outlineVariant,
    surfaceBright = o.surfaceBright, surfaceDim = o.surfaceDim, surfaceContainerLowest = o.surfaceContainerLowest,
    surfaceContainerLow = o.surfaceContainerLow, surfaceContainer = o.surfaceContainer,
    surfaceContainerHigh = o.surfaceContainerHigh, surfaceContainerHighest = o.surfaceContainerHighest,
)

/** What decides about colours. */
private data class Paint(val accent: String, val base: String, val mood: Mood, val dark: Boolean)

/** What the window shows at this moment, or nothing where that does not work. */
private suspend fun pictureOf(w: Window): ImageBitmap? = withTimeoutOrNull(250) {
    suspendCancellableCoroutine { then ->
        val v = w.decorView
        val b = runCatching { createBitmap(v.width, v.height) }.getOrNull()
        val asked = b != null && runCatching {
            PixelCopy.request(w, b, { r -> then.resume(if (r == PixelCopy.SUCCESS) b.asImageBitmap() else null) }, Handler(Looper.getMainLooper()))
        }.isSuccess
        if (!asked) then.resume(null)
    }
}

@Composable
fun ZrTheme(look: Look, content: @Composable () -> Unit) {
    val wanted = Paint(
        look.accent, look.base, look.mood,
        when (look.mood) {
            Mood.SYSTEM -> isSystemInDarkTheme()
            Mood.LIGHT -> false
            Mood.DARK, Mood.BLACK -> true
        },
    )
    // Whoever turned animations off in Android, or saves battery, gets none here either.
    val motion = look.motion && ValueAnimator.areAnimatorsEnabled()
    val window = LocalActivity.current?.window
    // New colours come up from under a picture of the old ones. Mixing the colours instead would
    // compose the whole page again for every frame.
    var worn by remember { mutableStateOf(wanted) }
    var old by remember { mutableStateOf<ImageBitmap?>(null) }
    val fade = remember { Animatable(0f) }
    LaunchedEffect(wanted) {
        if (wanted == worn) {
            old = null
            return@LaunchedEffect
        }
        old = if (motion && window != null) pictureOf(window) else null
        fade.snapTo(1f)
        worn = wanted
        if (old == null) return@LaunchedEffect
        // Not before the new ones are there.
        repeat(2) { withFrameNanos {} }
        fade.animateTo(0f, tween(420, easing = LinearOutSlowInEasing))
        old = null
    }
    val dark = worn.dark
    // The system's icons lie on our colours, which need not be those of the system.
    LaunchedEffect(window, dark) {
        if (window == null) return@LaunchedEffect
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = !dark
            isAppearanceLightNavigationBars = !dark
        }
        // The title bar of a window on a desktop, as on a tablet with a keyboard.
        if (Build.VERSION.SDK_INT >= 35) {
            val light = WindowInsetsController.APPEARANCE_LIGHT_CAPTION_BARS
            window.insetsController?.setSystemBarsAppearance(if (dark) 0 else light, light)
        }
    }
    val context = LocalContext.current
    val scheme = remember(worn) {
        val you = if (Build.VERSION.SDK_INT < 31 || YOU !in listOf(worn.accent, worn.base)) null
        else if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        val a = ACCENTS.find { it.first == worn.accent } ?: ACCENTS[0]
        val own = schemeOf(if (dark) a.second else a.third, dark, worn.base)
        val s = when {
            you == null -> own
            worn.accent != YOU -> own.on(you)
            worn.base.isEmpty() || worn.base == YOU -> you
            else -> you.on(schemeOf(you.primary, dark, worn.base))
        }
        if (worn.mood == Mood.BLACK) s.black() else s
    }
    val signs = remember(scheme, motion) {
        Signs(
            incomingFor(scheme.primary, dark), if (dark) Color(0xFF4FC98A) else Color(0xFF1D8A55),
            if (dark) Color(0xFFF0B04A) else Color(0xFFA86600), dark, motion,
        )
    }
    CompositionLocalProvider(LocalSigns provides signs) {
        MaterialExpressiveTheme(
            colorScheme = scheme, typography = Type,
            motionScheme = if (motion) MotionScheme.expressive() else Still,
        ) {
            Box(
                Modifier.drawWithContent {
                    drawContent()
                    old?.let { drawImage(it, alpha = fade.value) }
                },
            ) { content() }
        }
    }
}
