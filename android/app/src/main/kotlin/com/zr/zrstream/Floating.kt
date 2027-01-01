package com.zr.zrstream

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.Point
import android.graphics.Typeface
import android.hardware.input.InputManager
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowManager
import android.view.WindowManager.LayoutParams
import com.zr.zrstream.ui.ACCENTS
import com.zr.zrstream.ui.YOU
import com.zr.zrstream.ui.ms
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.roundToInt

/** A name and what it is: words, a battery, or both. */
data class SaidLine(val name: String, val value: String, val cell: Battery? = null)

/** What the floating numbers say: the delay, or nothing while no sound flows, and what was chosen beside it. */
data class Said(val ms: String, val color: Int, val hole: Boolean, val lines: List<SaidLine>, val graph: List<Float>)

private const val GREY = 0xFFB4BCC8.toInt()
private const val GOOD = 0xFF4FC98A.toInt()
private const val WARN = 0xFFF0B04A.toInt()
private const val BAD = 0xFFFF7A85.toInt()

/** The batteries that were chosen, each by name. [here]: those of this device. */
fun Floating.batteries(l: LinkView, here: Power): List<SaidLine> {
    fun line(name: String, b: Battery) = SaidLine(name, if (cells == Cells.ICON) "" else "${b.percent} %", b.takeIf { cells != Cells.PERCENT })
    fun worn(p: Power) = p.worn.mapNotNull { w -> w.percent?.let { line(w.name.take(18), Battery(it)) } }
    val name = when (l.kind) {
        Kind.PHONE -> "Phone"
        Kind.TABLET -> "Tablet"
        Kind.PC -> if (l.laptop) "Laptop" else "PC"
    }
    return Whose.entries.filter { it in whose }.flatMap { w ->
        when (w) {
            Whose.THERE -> listOfNotNull(l.power.battery?.let { line(name, it) })
            Whose.WORN -> worn(l.power)
            Whose.HERE -> listOfNotNull(here.battery?.let { line("This phone".mine, it) })
            Whose.MINE -> worn(here)
        }
    }
}

/** [fresh]: the preset was changed just now, which is told even to who does not want to see it all the time. */
fun Floating.say(l: LinkView?, accent: Int, hole: Boolean, preset: String, fresh: Boolean): Said {
    val lane = l?.main
    val r = lane?.report ?: Report()
    val flows = r.playing && r.delayMs > 0 && l?.paused == false
    val color = when {
        !flows -> GREY
        tint == Tint.ACCENT -> accent
        tint == Tint.DELAY && r.delayMs < 45 -> GOOD
        tint == Tint.DELAY && r.delayMs < 120 -> WARN
        else -> Color.WHITE
    }
    fun text(p: Part) = when {
        p == Part.PRESET -> preset.take(24)
        l == null || lane == null -> "\u2013"
        else -> when (p) {
            Part.GLITCHES -> "${r.glitches}"
            Part.HELD -> "${ms(r.heldMs)} ms"
            Part.JITTER -> "${ms(r.jitterMs)} ms"
            Part.LOST -> "${(r.loss * 10).roundToInt() / 10f} %"
            Part.RATE -> "${lane.kbps.roundToInt()} kbit/s"
            Part.BATTERY -> "\u2013"
            else -> l.name.take(24)
        }
    }
    fun lines(p: Part): List<SaidLine> {
        val some = if (p == Part.BATTERY && l != null) batteries(l, Hub.me.power) else emptyList()
        return some.ifEmpty { listOf(SaidLine(p.title, text(p))) }
    }
    val shown = Part.entries.filter { it != Part.GRAPH && (it in parts || fresh && it == Part.PRESET) }
    return Said(
        if (flows) ms(r.delayMs) else "\u2013", color, hole, shown.flatMap(::lines),
        if (Part.GRAPH in parts) l?.past.orEmpty() else emptyList(),
    )
}

/** Drawn by hand and only when a number changes, so that a game does not notice. */
class NumbersView(context: Context) : View(context) {
    private var look = Floating()
    private var said = Said("\u2013", GREY, false, emptyList(), emptyList())

    /** As wide as it was, so that it does not twitch with every number. */
    private var wide = 0f
    private val bold = context.resources.getFont(R.font.figtree_bold)
    private val plain = context.resources.getFont(R.font.figtree_regular)

    // Digits that are all as wide as each other.
    private val pen = Paint(Paint.ANTI_ALIAS_FLAG).apply { fontFeatureSettings = "tnum" }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val path = Path()

    fun show(s: Said, f: Floating) {
        if (s == said && f == look && wide > 0) return
        // With other lines it may become narrower again.
        if (f != look || s.lines.map { it.name } != said.lines.map { it.name }) wide = 0f
        said = s
        look = f
        contentDescription = (listOf("${s.ms} ms") + s.lines.map { "${it.name} ${it.value.ifEmpty { it.cell?.let { b -> "${b.percent} %" }.orEmpty() }}" }).joinToString()
        requestLayout()
        invalidate()
    }

    override fun onMeasure(w: Int, h: Int) {
        val (x, y) = lay(null)
        wide = max(wide, x)
        setMeasuredDimension(ceil(wide).toInt(), ceil(y).toInt())
    }

    override fun onDraw(c: Canvas) {
        val z = z()
        fill.color = 0xFF0C0F14.toInt()
        fill.alpha = (look.back * 255).roundToInt()
        val round = minOf(14 * z, height / 2f)
        c.drawRoundRect(0f, 0f, width.toFloat(), height.toFloat(), round, round, fill)
        lay(c)
    }

    private fun z() = resources.displayMetrics.density * look.size

    /** Puts everything in its place, or without a canvas only says how much room it takes. */
    private fun lay(c: Canvas?): Pair<Float, Float> {
        val z = z()
        val (padX, padY) = 12 * z to 8 * z
        val small = 12 * z
        val high = 30 * z
        fun set(size: Float, face: Typeface) {
            pen.typeface = face
            pen.textSize = size
        }
        fun wide(size: Float, face: Typeface, t: String): Float {
            set(size, face)
            return pen.measureText(t)
        }
        fun put(x: Float, base: Float, size: Float, face: Typeface, color: Int, t: String): Float {
            set(size, face)
            pen.color = color
            // For when nothing dark is behind it.
            pen.setShadowLayer(1.5f * z, 0f, 0.6f * z, 0x99000000.toInt())
            c?.drawText(t, x, base, pen)
            return pen.measureText(t)
        }
        val base = padY + high * 0.78f
        var x = padX + 13 * z
        x += put(x, base, 25 * z, bold, said.color, said.ms) + 4 * z
        x += put(x, base, 13 * z, plain, GREY, "ms")
        fill.color = if (said.hole) BAD else said.color
        c?.drawCircle(padX + 4 * z, padY + high * 0.5f, 4 * z, fill)
        val graph = Part.GRAPH in look.parts
        if (look.flat) {
            for (l in said.lines) {
                x += 14 * z
                x += put(x, base, small, plain, GREY, l.name) + 5 * z
                x += cell(c, l, x, base, z)
                x += put(x, base, small, bold, Color.WHITE, l.value)
            }
            if (graph) {
                x += 14 * z
                c?.let { graph(it, x, padY + 5 * z, 64 * z, high - 10 * z, z) }
                x += 64 * z
            }
            return x + padX to padY * 2 + high
        }
        // Names at the left, numbers at the right edge.
        var right = said.lines.maxOfOrNull { padX + wide(small, plain, it.name) + 14 * z + cell(null, it, 0f, 0f, z) + wide(small, bold, it.value) } ?: 0f
        right = maxOf(right, x, if (graph) padX + 96 * z else 0f)
        if (c != null) right = width - padX
        var y = padY + high + if (said.lines.isEmpty()) 0f else 2 * z
        for (l in said.lines) {
            put(padX, y + small, small, plain, GREY, l.name)
            val at = right - wide(small, bold, l.value)
            cell(c, l, at - cell(null, l, 0f, 0f, z), y + small, z)
            put(at, y + small, small, bold, Color.WHITE, l.value)
            y += 17 * z
        }
        if (graph) {
            y += 4 * z
            c?.let { graph(it, padX, y, right - padX, 24 * z, z) }
            y += 24 * z
        }
        return right + padX to y + padY
    }

    /** The battery before a number, or instead of one. Gives how much room it takes. */
    private fun cell(c: Canvas?, l: SaidLine, x: Float, base: Float, z: Float): Float {
        val b = l.cell ?: return 0f
        val (w, h) = 21 * z to 10 * z
        if (c != null) {
            val thick = 1.1f * z
            val nub = 1.4f * z
            val top = base - h + 0.6f * z
            val body = w - nub * 1.6f
            line.color = GREY
            line.strokeWidth = thick
            c.drawRoundRect(x + thick / 2, top + thick / 2, x + body - thick / 2, top + h - thick / 2, 3 * z, 3 * z, line)
            fill.color = GREY
            c.drawRoundRect(x + w - nub, top + h * 0.32f, x + w, top + h * 0.68f, nub / 2, nub / 2, fill)
            fill.color = if (b.charging) GOOD else if (b.percent <= 15) BAD else if (b.percent <= 30) WARN else Color.WHITE
            val gap = thick * 2.1f
            c.drawRoundRect(x + gap, top + gap, x + gap + (body - gap * 2) * b.percent.coerceIn(8, 100) / 100, top + h - gap, 1.4f * z, 1.4f * z, fill)
        }
        return if (l.value.isEmpty()) w else w + 5 * z
    }

    private fun graph(c: Canvas, l: Float, t: Float, w: Float, h: Float, z: Float) {
        val v = said.graph
        if (v.size < 2) return
        // From the least to the most, but a calm line stays calm.
        val (min, max) = v.min() to v.max()
        val span = maxOf(max - min, 10f) * 1.1f
        path.rewind()
        v.forEachIndexed { i, n ->
            val x = l + w * i / (v.size - 1)
            val y = t + h * (0.5f - (n - (min + max) / 2) / span)
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        line.color = said.color
        line.strokeWidth = 1.7f * z
        c.drawPath(path, line)
    }
}

/** The numbers on top of other apps, once Android allows that. Not over our own, which shows them anyway. */
@SuppressLint("StaticFieldLeak") // Made with the app itself, which lives as long.
object Overlay {
    private const val WHILE = 3000L
    private var view: NumbersView? = null
    private var held = false

    private var peer = ""
    private var holes = 0L
    private var holeAt = -WHILE
    private var preset = ""
    private var presetAt = -WHILE

    fun may(app: Context) = Settings.canDrawOverlays(app)

    fun follow(app: Context, s: Snapshot) {
        val f = Hub.look.floating
        if (!f.on || s.links.isEmpty() || Hub.watched || !may(app)) return hide(app)
        val said = say(app, f)
        val v = view ?: NumbersView(app).also(::touch)
        v.show(said, f)
        if (held) return
        v.measure(0, 0)
        val p = place(app, f, v.measuredWidth, v.measuredHeight)
        val w = app.getSystemService(WindowManager::class.java)
        // The permission can go at any moment.
        runCatching { if (view == null) w.addView(v, p) else w.updateViewLayout(v, p) }.onSuccess { view = v }
    }

    private fun hide(app: Context) {
        val v = view ?: return
        view = null
        held = false
        runCatching { app.getSystemService(WindowManager::class.java).removeView(v) }
    }

    fun say(context: Context, f: Floating): Said {
        val l = Hub.link
        val now = SystemClock.elapsedRealtime()
        if (l != null) {
            val n = listOfNotNull(l.give, l.take).sumOf { it.report.glitches }
            if (peer == l.peer && n > holes) holeAt = now
            peer = l.peer
            holes = n
        }
        val name = Hub.nameOf(Hub.presetNow)
        if (name != preset) {
            if (preset.isNotEmpty()) presetAt = now
            preset = name
        }
        return f.say(l, accent(context), now - holeAt < WHILE, name, now - presetAt < WHILE)
    }

    private fun accent(context: Context): Int {
        val name = Hub.look.accent
        if (name == YOU && Build.VERSION.SDK_INT >= 31) return context.getColor(android.R.color.system_accent1_200)
        val c = (ACCENTS.find { it.first == name } ?: ACCENTS[0]).second
        return Color.rgb(c.red, c.green, c.blue)
    }

    private fun screen(app: Context): Point {
        val w = app.getSystemService(WindowManager::class.java)
        if (Build.VERSION.SDK_INT >= 30) return w.maximumWindowMetrics.bounds.let { Point(it.width(), it.height()) }
        @Suppress("DEPRECATION")
        return Point().also { w.defaultDisplay.getRealSize(it) }
    }

    private fun place(app: Context, f: Floating, wide: Int, high: Int): LayoutParams {
        var flags = LayoutParams.FLAG_NOT_FOCUSABLE or LayoutParams.FLAG_LAYOUT_IN_SCREEN or LayoutParams.FLAG_LAYOUT_NO_LIMITS
        if (f.through) flags = flags or LayoutParams.FLAG_NOT_TOUCHABLE
        val p = LayoutParams(wide, high, LayoutParams.TYPE_APPLICATION_OVERLAY, flags, PixelFormat.TRANSLUCENT)
        p.gravity = Gravity.TOP or Gravity.LEFT
        val s = screen(app)
        p.x = (f.x * (s.x - wide)).roundToInt()
        p.y = (f.y * (s.y - high)).roundToInt()
        p.title = "zrStream"
        if (Hub.look.motion) p.windowAnimations = android.R.style.Animation_Toast
        p.layoutInDisplayCutoutMode =
            if (Build.VERSION.SDK_INT >= 30) LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS else LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        if (Build.VERSION.SDK_INT >= 30) p.setFitInsetsTypes(0)
        // Android only lets touches through to the app below if that can be seen well enough.
        if (f.through && Build.VERSION.SDK_INT >= 31) p.alpha = app.getSystemService(InputManager::class.java).maximumObscuringOpacityForTouch
        return p
    }

    /** Drag it anywhere, tap it for the next preset. */
    @SuppressLint("ClickableViewAccessibility") // A click does the same.
    private fun touch(v: NumbersView) {
        val app = v.context
        val w = app.getSystemService(WindowManager::class.java)
        val slop = ViewConfiguration.get(app).scaledTouchSlop
        var from = Point()
        var x = 0f
        var y = 0f
        v.setOnClickListener {
            Hub.nextPreset()
            follow(app, Hub.snap)
        }
        v.setOnTouchListener { _, e ->
            val p = v.layoutParams as LayoutParams
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    from = Point(p.x, p.y)
                    x = e.rawX
                    y = e.rawY
                }
                MotionEvent.ACTION_MOVE -> {
                    if (!held && max(abs(e.rawX - x), abs(e.rawY - y)) > slop) held = true
                    if (held) {
                        val s = screen(app)
                        p.x = (from.x + e.rawX - x).roundToInt().coerceIn(0, max(0, s.x - v.width))
                        p.y = (from.y + e.rawY - y).roundToInt().coerceIn(0, max(0, s.y - v.height))
                        runCatching { w.updateViewLayout(v, p) }
                    }
                }
                MotionEvent.ACTION_UP -> if (held) {
                    val s = screen(app)
                    held = false
                    // As a share, so that it fits when the screen is turned.
                    Hub.editLook { copy(floating = floating.copy(x = p.x / max(1f, s.x - v.width.toFloat()), y = p.y / max(1f, s.y - v.height.toFloat()))) }
                } else {
                    v.performClick()
                }
                MotionEvent.ACTION_CANCEL -> held = false
            }
            true
        }
    }
}
