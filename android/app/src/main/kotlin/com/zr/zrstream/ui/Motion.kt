package com.zr.zrstream.ui

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateBounds
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseOutCubic
import androidx.compose.animation.core.EaseOutQuint
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LookaheadScope
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

// How things come, go and move. All of it asks the theme's motion scheme, so the switch under
// Settings turns off all of it.

/** For those who do not want anything to move. */
object Still : MotionScheme {
    override fun <T> defaultSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> fastSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> slowSpatialSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> defaultEffectsSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> fastEffectsSpec(): FiniteAnimationSpec<T> = snap()
    override fun <T> slowEffectsSpec(): FiniteAnimationSpec<T> = snap()
}

/**
 * For sizes. Springs shoot past where they go, and something smaller than nothing is a crash. This
 * stays between the two ends, also when it is sent elsewhere halfway.
 */
@Composable
private fun <T> sizing(): FiniteAnimationSpec<T> =
    if (MaterialTheme.motionScheme === Still) snap() else tween(380, easing = EaseOutCubic)

/** How far the app is with opening, in ms. Only read while drawing. */
class Opening(private val at: Animatable<Float, *>?) {
    /** How much the one at [place] is there, 0 to 1: one after another, as a wave. */
    fun of(place: Int): Float {
        val now = at?.value ?: return 1f
        return EaseOutQuint.transform(((now - 40 - minOf(place, 12) * 55) / 460f).coerceIn(0f, 1f))
    }
}

val LocalOpening = staticCompositionLocalOf { Opening(null) }

/** Plays once when the app opens, and not again when the phone is turned. */
@Composable
fun rememberOpening(): Opening {
    var done by rememberSaveable { mutableStateOf(false) }
    val still = MaterialTheme.motionScheme === Still
    val at = remember { if (done || still) null else Animatable(0f) }
    LaunchedEffect(Unit) {
        at?.animateTo(OPENS.toFloat(), tween(OPENS, easing = LinearEasing))
        done = true
    }
    return remember { Opening(at) }
}

private const val OPENS = 1200

/** The page something is on. */
class Room(val scope: LookaheadScope) {
    /** What is there when a page opens comes with the page, not by itself. */
    var open = false
}

val LocalRoom = staticCompositionLocalOf<Room?> { null }

/** Goes to its new place and size instead of jumping there. */
@Composable
fun Modifier.glide(): Modifier {
    val room = LocalRoom.current ?: return this
    val spec = sizing<Rect>()
    return animateBounds(room.scope, boundsTransform = { _, _ -> spec })
}

/** Grows into view when it is new on a page that was already open. */
@Composable
fun Modifier.arrive(): Modifier {
    val room = LocalRoom.current
    val a = remember { Animatable(if (room?.open == true) 0f else 1f) }
    val spec = MaterialTheme.motionScheme.defaultSpatialSpec<Float>()
    LaunchedEffect(Unit) { a.animateTo(1f, spec) }
    return graphicsLayer {
        alpha = a.value.coerceIn(0f, 1f)
        scaleX = 0.85f + 0.15f * a.value
        scaleY = scaleX
    }
}

@Composable
private fun come(): EnterTransition {
    val m = MaterialTheme.motionScheme
    return fadeIn(m.defaultEffectsSpec()) + expandVertically(sizing(), Alignment.Top) + scaleIn(m.defaultSpatialSpec(), 0.94f)
}

@Composable
private fun leave(): ExitTransition {
    val m = MaterialTheme.motionScheme
    return fadeOut(m.fastEffectsSpec()) + shrinkVertically(sizing(), Alignment.Top) + scaleOut(m.defaultSpatialSpec(), 0.94f)
}

private class Last<T>(var value: T)

/** Comes and goes with [value], and still shows the last one while it goes. */
@Composable
fun <T : Any> Show(value: T?, modifier: Modifier = Modifier, gap: Dp = 12.dp, content: @Composable (T) -> Unit) {
    val last = remember { Last(value) }
    val shown = value ?: last.value
    last.value = shown
    AnimatedVisibility(value != null, modifier, come(), leave()) { if (shown != null) Stack(gap = gap) { content(shown) } }
}

@Composable
fun Show(on: Boolean, modifier: Modifier = Modifier, gap: Dp = 12.dp, content: @Composable () -> Unit) =
    Show(if (on) Unit else null, modifier, gap) { content() }

/** The same for something in a row. */
@Composable
fun Beside(on: Boolean, content: @Composable () -> Unit) {
    val m = MaterialTheme.motionScheme
    AnimatedVisibility(
        on, Modifier,
        fadeIn(m.defaultEffectsSpec()) + expandHorizontally(sizing()) + scaleIn(m.defaultSpatialSpec(), 0.6f),
        fadeOut(m.fastEffectsSpec()) + shrinkHorizontally(sizing()) + scaleOut(m.defaultSpatialSpec(), 0.6f),
    ) { content() }
}

private class Held<T>(var item: T, there: Boolean) {
    val state = MutableTransitionState(there)
}

/** A list whose members come, go and trade places. */
@Composable
fun <T : Any> Each(items: List<T>, id: (T) -> Any, content: @Composable (T) -> Unit) {
    val room = LocalRoom.current
    val held = remember { mutableMapOf<Any, Held<T>>() }
    val order = remember { mutableListOf<Any>() }
    val now = items.associateBy(id)
    held.entries.removeAll { (k, h) -> k !in now && h.state.isIdle && !h.state.currentState }
    // Those on their way out stay where they were.
    val old = order.toList()
    order.clear()
    order.addAll(now.keys)
    old.forEachIndexed { i, k -> if (k !in now && k in held) order.add(i.coerceAtMost(order.size), k) }
    for (k in order) {
        val h = held.getOrPut(k) { Held(now.getValue(k), room?.open != true) }
        now[k]?.let { h.item = it }
        h.state.targetState = k in now
        val item = h.item
        key(k) { AnimatedVisibility(h.state, Modifier.glide(), come(), leave()) { Stack { content(item) } } }
    }
}

/** One thing takes the place of another: the new one rises, the old one leaves at the top. */
@Composable
fun <T> Swap(
    now: T, modifier: Modifier = Modifier, at: Alignment = Alignment.TopStart, key: (T) -> Any? = { it }, content: @Composable (T) -> Unit,
) {
    val m = MaterialTheme.motionScheme
    val size = sizing<IntSize>()
    AnimatedContent(
        now, modifier,
        transitionSpec = {
            val come = fadeIn(m.defaultEffectsSpec()) + slideInVertically(m.defaultSpatialSpec()) { it / 2 } + scaleIn(m.defaultSpatialSpec(), 0.8f)
            val leave = fadeOut(m.fastEffectsSpec()) + slideOutVertically(m.defaultSpatialSpec()) { -it / 2 } + scaleOut(m.defaultSpatialSpec(), 0.8f)
            come togetherWith leave using SizeTransform(false) { _, _ -> size }
        },
        contentAlignment = at, label = "swap", contentKey = key,
    ) { content(it) }
}

/**
 * Steps after each other: the next one slides in from the right, going back slides it out again.
 * With a gesture the first bit of that follows the finger, and the rest is quick.
 */
@Composable
fun Steps(now: Int, onBack: () -> Unit, modifier: Modifier = Modifier, content: @Composable (Int) -> Unit) {
    val seek = remember { SeekableTransitionState(now) }
    val scope = rememberCoroutineScope()
    val still = MaterialTheme.motionScheme === Still
    // On its way back because the finger changed its mind. Whatever comes next wins.
    var returning by remember { mutableStateOf<Job?>(null) }
    LaunchedEffect(now) {
        returning?.cancel()
        // What the finger did already takes no time any more.
        val left = if (seek.targetState == now) 1 - seek.fraction else 1f
        if (still) seek.snapTo(now) else seek.animateTo(now, tween((SLIDE * left).toInt(), easing = if (left < 1) LinearOutSlowInEasing else FastOutSlowInEasing))
    }
    PredictiveBackHandler(now > 0) { events ->
        returning?.cancel()
        try {
            events.collect { if (!still) seek.seekTo(it.progress * HELD, now - 1) }
            onBack()
        } catch (e: CancellationException) {
            returning = scope.launch {
                animate(seek.fraction, 0f, animationSpec = tween(SLIDE / 2)) { v, _ -> launch { if (v > 0f) seek.seekTo(v, now - 1) } }
                seek.snapTo(now)
            }
            throw e
        }
    }
    rememberTransition(seek, "steps").AnimatedContent(
        modifier,
        transitionSpec = {
            // Even here, so that it stays under the finger. How it speeds up is said above.
            val even = tween<IntOffset>(SLIDE, easing = LinearEasing)
            val way = if (targetState > initialState) 1 else -1
            if (still) {
                EnterTransition.None togetherWith ExitTransition.None
            } else {
                slideInHorizontally(even) { it * way } togetherWith slideOutHorizontally(even) { -it * way }
            }
        },
    ) { content(it) }
}

/** How long one step takes, in ms, and how much of it a finger alone can do. */
private const val SLIDE = 260
private const val HELD = 0.4f

/** Things below each other. The gap before one that comes or goes grows and shrinks with it. */
@Composable
fun Stack(modifier: Modifier = Modifier, gap: Dp = 12.dp, content: @Composable () -> Unit) {
    Layout(content, modifier) { all, room ->
        val placed = all.map { it.measure(room.copy(minWidth = 0, minHeight = 0)) }
        val most = gap.roundToPx()
        var y = 0
        var before = 0
        val spots = placed.map { p ->
            if (y > 0) y += minOf(most, p.height, before)
            if (p.height > 0) before = p.height
            y.also { y += p.height }
        }
        val w = (placed.maxOfOrNull { it.width } ?: 0).coerceIn(room.minWidth, room.maxWidth)
        layout(w, y.coerceAtLeast(room.minHeight)) { placed.forEachIndexed { i, p -> p.placeRelative(0, spots[i]) } }
    }
}

/** Changes colour gently. */
@Composable
fun tint(to: Color): Color = animateColorAsState(to, MaterialTheme.motionScheme.defaultEffectsSpec(), label = "tint").value

/** From nothing to [to] when it shows up, and from there to every new one. */
@Composable
fun grown(to: Float): Float {
    val a = remember { Animatable(0f) }
    val spec = MaterialTheme.motionScheme.slowSpatialSpec<Float>()
    LaunchedEffect(to) { a.animateTo(to, spec) }
    return a.value
}
