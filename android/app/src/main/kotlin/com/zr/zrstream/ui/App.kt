package com.zr.zrstream.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.NetworkCheck
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.ShortNavigationBar
import androidx.compose.material3.ShortNavigationBarItem
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LookaheadScope
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zr.zrstream.Gate
import com.zr.zrstream.Hub
import com.zr.zrstream.Level
import kotlin.math.PI
import kotlin.math.sin
import kotlinx.serialization.json.put

enum class Page(val title: String, val icon: ImageVector) {
    HOME("Home", Icons.Rounded.Home), SOUND("Sound", Icons.Rounded.GraphicEq), QUALITY("Quality", Icons.Rounded.Tune),
    TEST("Test", Icons.Rounded.NetworkCheck), SETTINGS("Settings", Icons.Rounded.Settings),
}

@Composable
fun App(gate: Gate, first: Page = Page.HOME) {
    var page by rememberSaveable { mutableStateOf(first) }
    ZrTheme(Hub.look) {
        Listen(gate)
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            if (!Hub.look.welcomed) {
                Welcome(gate)
                SnackHost()
                Questions(gate)
                return@Surface
            }
            CompositionLocalProvider(LocalOpening provides rememberOpening()) {
                BoxWithConstraints {
                    val wide = maxWidth >= 640.dp
                    if (wide) {
                        Row(Modifier.safeDrawingPadding()) {
                            NavigationRail(containerColor = MaterialTheme.colorScheme.background) {
                                Spacer(Modifier.weight(1f))
                                for (p in Page.entries) {
                                    NavigationRailItem(p == page, { page = p }, { Icon(p.icon, null) }, label = { Text(p.title) })
                                }
                                Spacer(Modifier.weight(1f))
                            }
                            Pages(page, gate, Modifier.weight(1f))
                        }
                    } else {
                        Column {
                            Pages(page, gate, Modifier.weight(1f).statusBarsPadding())
                            ShortNavigationBar(containerColor = MaterialTheme.colorScheme.surfaceContainer) {
                                for (p in Page.entries) {
                                    ShortNavigationBarItem(p == page, { page = p }, { Icon(p.icon, null) }, { Text(p.title) })
                                }
                            }
                        }
                    }
                    SnackbarHost(Talk.host, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (wide) 8.dp else 72.dp))
                }
            }
            Questions(gate)
        }
    }
}

/** What happens beside the pages. It reads what changes many times a second, and all around it would be drawn anew each time. */
@Composable
private fun Listen(gate: Gate) {
    LaunchedEffect(Hub.look.screenOn, Hub.linked) { gate.keepOn(Hub.look.screenOn && Hub.linked) }
    LaunchedEffect(Hub.notices) {
        for (n in Hub.notices) {
            Hub.send("seen") { put("notice", n.id) }
            Talk.say(n.text)
        }
    }
}

/** Words at the bottom, where there is no bar. */
@Composable
private fun SnackHost() = Box(Modifier.fillMaxSize().safeDrawingPadding(), Alignment.BottomCenter) { SnackbarHost(Talk.host) }

@Composable
private fun Pages(page: Page, gate: Gate, modifier: Modifier) {
    val m = MaterialTheme.motionScheme
    val opening = LocalOpening.current
    // Pages are beside each other, not on top: going back leaves the app from any of them.
    AnimatedContent(
        page, modifier.graphicsLayer { translationY = 28.dp.toPx() * (1 - opening.of(1)) },
        transitionSpec = {
            (fadeIn(m.defaultEffectsSpec()) + slideInVertically(m.defaultSpatialSpec()) { it / 24 }) togetherWith fadeOut(m.fastEffectsSpec())
        },
        label = "page",
    ) { p ->
        // Every page starts at its top.
        key(p) {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val two = maxWidth >= 800.dp
                val most = if (two) 1240.dp else 720.dp
                CompositionLocalProvider(LocalWide provides two) {
                    Column(
                        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 20.dp),
                        Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally,
                    ) {
                        Header(p, most)
                        // Inside what scrolls, so that scrolling is not taken for moving.
                        LookaheadScope {
                            val room = remember { Room(this) }
                            LaunchedEffect(Unit) {
                                withFrameNanos {}
                                room.open = true
                            }
                            CompositionLocalProvider(LocalRoom provides room) {
                                Shelves(if (two) 2 else 1, Modifier.widthIn(max = most)) {
                                    when (p) {
                                        Page.HOME -> Home(gate)
                                        Page.SOUND -> Sound()
                                        Page.QUALITY -> Quality()
                                        Page.TEST -> Test()
                                        Page.SETTINGS -> SettingsPage(gate)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Header(p: Page, most: Dp) {
    Row(Modifier.widthIn(max = most).fillMaxWidth().padding(top = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Row(Modifier.weight(1f), Arrangement.spacedBy(9.dp), Alignment.CenterVertically) {
            if (p == Page.HOME) Logo(26.dp)
            // The smallest phones have room for the mark or the name, not both.
            val small = LocalConfiguration.current.screenWidthDp < 350
            if (p != Page.HOME || !small) Text(if (p == Page.HOME) "zrStream" else p.title, style = MaterialTheme.typography.titleLarge, maxLines = 1)
        }
        Box {
            Choice(listOf(Level.BASIC to "Basic", Level.MORE to "More", Level.POWER to "Power"), Hub.config.level, wide = false) {
                Hub.edit { copy(level = it) }
            }
        }
    }
}

/** Room for two columns, as on a tablet or an unfolded phone. */
val LocalWide = staticCompositionLocalOf { false }

/** Puts something over both columns. */
const val ACROSS = "across"

/** Panes below each other, or in two columns: each goes where there is more room. */
@Composable
fun Shelves(columns: Int, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val opening = LocalOpening.current
    Layout(content, modifier.fillMaxWidth()) { all, room ->
        val gap = 12.dp.roundToPx()
        val narrow = (room.maxWidth - gap * (columns - 1)) / columns
        val ends = IntArray(columns)
        val spots = all.map { m ->
            val across = columns == 1 || m.layoutId == ACROSS
            val w = if (across) room.maxWidth else narrow
            val placed = m.measure(Constraints(minWidth = w, maxWidth = w))
            val column = if (across) 0 else ends.indices.minBy { ends[it] }
            val y = if (across) ends.max() else ends[column]
            // One on its way in or out takes its gap along.
            val end = y + placed.height + minOf(gap, placed.height)
            if (across) ends.fill(end) else ends[column] = end
            Triple(placed, column * (narrow + gap), y)
        }
        layout(room.maxWidth, (ends.max() - gap).coerceAtLeast(0)) {
            spots.forEachIndexed { i, (p, x, y) -> p.placeRelativeWithLayer(x, y) { alpha = opening.of(i + 1) } }
        }
    }
}

/** The mark of the app: two waves, one each way. */
@Composable
fun Logo(size: Dp) {
    val colors = listOf(MaterialTheme.colorScheme.primary, LocalSigns.current.incoming)
    Canvas(Modifier.size(size)) {
        val w = this.size.width
        colors.forEachIndexed { i, c ->
            val path = Path()
            for (n in 0..20) {
                val t = n / 20f
                val at = Offset(w * (0.08f + 0.84f * t), w * (0.36f + 0.32f * i) - sin(t * 2 * PI.toFloat()) * w * 0.13f)
                if (n == 0) path.moveTo(at.x, at.y) else path.lineTo(at.x, at.y)
            }
            drawPath(path, c, style = Stroke(w * 0.13f, cap = StrokeCap.Round))
        }
    }
}
