// The phone's sidebar: each space and its threads with what they are doing, the shelves of
// snoozed and settled threads, and a button to start one.

package com.hyprspace.android.ui.home

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.hyprspace.android.App
import com.hyprspace.android.R
import com.hyprspace.android.data.Notes
import com.hyprspace.android.net.Ask
import com.hyprspace.android.net.Board
import com.hyprspace.android.net.BoardKind
import com.hyprspace.android.net.BoardSpace
import com.hyprspace.android.net.BoardStatus
import com.hyprspace.android.net.BoardThread
import com.hyprspace.android.net.Checks
import com.hyprspace.android.net.Conn
import com.hyprspace.android.net.Pr
import com.hyprspace.android.net.PrState
import com.hyprspace.android.net.Review
import com.hyprspace.android.net.Shelf
import com.hyprspace.android.net.SnoozeUntil
import com.hyprspace.android.net.Strain
import com.hyprspace.android.ui.AgentMark
import com.hyprspace.android.ui.ConnStrip
import com.hyprspace.android.ui.Feel
import com.hyprspace.android.ui.Glide
import com.hyprspace.android.ui.LocalHues
import com.hyprspace.android.ui.Mono
import com.hyprspace.android.ui.Pill
import com.hyprspace.android.ui.Shared
import com.hyprspace.android.ui.SpaceTag
import com.hyprspace.android.ui.StatusMark
import com.hyprspace.android.ui.UpdateStrip
import com.hyprspace.android.ui.ago
import com.hyprspace.android.ui.clickableQuiet
import com.hyprspace.android.ui.elapsed
import com.hyprspace.android.ui.feel
import com.hyprspace.android.ui.felt
import com.hyprspace.android.ui.start.NewThreadScreen
import com.hyprspace.android.ui.start.OpenStarted
import com.hyprspace.android.ui.thread.STARTED
import com.hyprspace.android.ui.ticking
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun HomeScreen(app: App, onOpen: (Long) -> Unit, onSettings: () -> Unit, onPair: () -> Unit, current: Long? = null) {
    val h = LocalHues.current
    val conn by app.link.conn.collectAsStateWithLifecycle()
    val board by app.link.board.collectAsStateWithLifecycle()
    val saved by app.store.saved.collectAsStateWithLifecycle()
    var starting by remember { mutableStateOf<Long?>(null) }
    var computers by remember { mutableStateOf(false) }
    var usage by remember { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf<String?>(null) }
    val snack = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val host = LocalView.current
    val undo: (String, () -> Unit) -> Unit = { text, back ->
        scope.launch {
            snack.currentSnackbarData?.dismiss()
            if (snack.showSnackbar(text, "Undo", duration = SnackbarDuration.Long) == SnackbarResult.ActionPerformed) {
                host.feel(Feel.Tap)
                back()
            }
        }
    }
    // a thread just asked for: the threads there were before, to spot the new one
    var before by remember { mutableStateOf<Set<Long>?>(null) }
    LaunchedEffect(board) {
        val known = before ?: return@LaunchedEffect
        val made = board?.threads?.firstOrNull { it.id !in known } ?: return@LaunchedEffect
        before = null
        onOpen(made.id)
    }
    var asked by remember { mutableStateOf<Long?>(null) }
    OpenStarted(app, asked) {
        asked = null
        onOpen(it)
    }
    val name = (conn as? Conn.Online)?.desktop ?: saved.current()?.name ?: "HyprSpace"
    val list = rememberLazyListState()
    val atTop by remember { derivedStateOf { list.firstVisibleItemIndex == 0 } }
    // the space the list is narrowed to, while it still has threads
    val only = saved.space?.takeIf { id -> board?.threads?.any { it.space == id } == true }
    // where New thread starts: the narrowed space, else the space of the thread on top
    val fresh = {
        val b = board
        only ?: b?.threads?.filter { it.shelf == Shelf.Active }?.maxByOrNull { it.rank }?.space ?: b?.spaces?.firstOrNull()?.id
    }
    LaunchedEffect(app.nav.starting, board == null) {
        if (app.nav.starting && board != null) {
            starting = fresh()
            app.nav.starting = false
        }
    }

    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        query?.let { q -> Search(q, onQuery = { query = it }, onClose = { query = null }) } ?: Row(
            Modifier.fillMaxWidth().padding(start = 18.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).clickableQuiet { computers = true }) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Crossfade(name, Modifier.weight(1f, fill = false), label = "computer") { n ->
                        Text(n, style = MaterialTheme.typography.titleLarge, color = h.text1, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    Icon(painterResource(R.drawable.ic_chevron_down), "Switch computer", Modifier.padding(start = 6.dp).size(18.dp), tint = h.text3)
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    val (dot, label) = when (val c = conn) {
                        is Conn.Online -> h.ok to listOf("Connected", c.via).filter { it.isNotEmpty() }.joinToString(" · ")
                        is Conn.Denied -> h.error to "Not connected"
                        else -> h.busy to "Connecting"
                    }
                    Box(Modifier.size(7.dp).clip(RoundedCornerShape(50)).background(dot))
                    Text(label, style = MaterialTheme.typography.bodySmall, color = h.text3)
                }
            }
            if (board?.threads?.isNotEmpty() == true) {
                IconButton(onClick = { query = "" }) {
                    Icon(painterResource(R.drawable.ic_search), "Search threads", Modifier.size(20.dp), tint = h.text2)
                }
            }
            if (board?.usage?.isNotEmpty() == true) {
                IconButton(onClick = { usage = true }) {
                    Icon(painterResource(R.drawable.ic_gauge), "Usage", Modifier.size(20.dp), tint = h.text2)
                }
            }
            IconButton(onClick = onSettings) {
                Icon(painterResource(R.drawable.ic_settings), "Settings", Modifier.size(20.dp), tint = h.text2)
            }
        }
        ConnStrip(conn) { app.link.start(); app.link.nudge() }
        val update by app.updater.state.collectAsStateWithLifecycle()
        UpdateStrip(update) { app.updater.install() }
        app.nav.shared?.let { SharedStrip(it) { app.nav.shared = null } }
        board?.strain?.takeIf { it.any }?.let { StrainStrip(it) }
        Crossfade(
            board == null,
            Modifier.weight(1f).clip(RoundedCornerShape(topStart = 26.dp, topEnd = 26.dp)).background(h.canvas),
            label = "board",
        ) { waiting ->
            val b = board
            if (waiting || b == null) {
                Waiting(conn)
            } else {
                val q = query?.trim().orEmpty()
                val names = b.spaces.associate { it.id to it.name }
                val found = b.copy(
                    threads = b.threads.filter { t ->
                        if (q.isEmpty()) {
                            only == null || t.space == only
                        } else {
                            t.title.contains(q, ignoreCase = true) || names[t.space].orEmpty().contains(q, ignoreCase = true)
                        }
                    },
                )
                Threads(
                    found,
                    list = list,
                    notes = app.notes,
                    // only worth a row when there's more than one space to pick from
                    filters = b.spaces.filter { s -> b.threads.any { it.space == s.id } }.takeIf { it.size > 1 && q.isEmpty() }.orEmpty(),
                    only = only,
                    onFilter = { id -> app.store.update { it.copy(space = id) } },
                    current = current,
                    searching = q.isNotEmpty(),
                    onOpen = onOpen,
                    onSettle = { t, on -> app.link.ask(Ask.Settle(t, on)) },
                    onSnooze = if (app.link.desktopAtLeast(SNOOZE)) { t, until -> app.link.ask(Ask.Snooze(t, until)) } else null,
                    onPin = if (app.link.desktopAtLeast(PINS)) { t, on -> app.link.ask(Ask.Pin(t, on)) } else null,
                    undo = undo,
                )
            }
        }
    }

    SnackbarHost(
        snack,
        Modifier.fillMaxSize().navigationBarsPadding().padding(bottom = 84.dp),
    ) { data ->
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            Snackbar(
                data,
                Modifier.padding(horizontal = 16.dp),
                shape = RoundedCornerShape(12.dp),
                containerColor = h.surface3,
                contentColor = h.text1,
                actionColor = h.accent,
            )
        }
    }

    if (computers) {
        ComputersSheet(app, onPair = onPair, onDismiss = { computers = false })
    }

    if (usage) {
        board?.let { UsageSheet(it, onDismiss = { usage = false }) }
    }

    if (board?.spaces?.isNotEmpty() == true) {
        Box(Modifier.fillMaxSize().navigationBarsPadding().padding(20.dp), contentAlignment = Alignment.BottomEnd) {
            ExtendedFloatingActionButton(
                onClick = { starting = fresh() },
                // out of the way of the rows once the list moves
                expanded = atTop,
                containerColor = h.accent,
                contentColor = h.onAccent,
                shape = RoundedCornerShape(14.dp),
                icon = { Icon(painterResource(R.drawable.ic_plus), null, Modifier.size(18.dp)) },
                text = { Text("New thread") },
            )
        }
    }

    AnimatedContent(
        starting.takeIf { board != null },
        transitionSpec = {
            val rise = slideInVertically(tween(380, easing = Glide)) { it / 10 } + fadeIn(tween(240))
            val sink = slideOutVertically(tween(260, easing = Glide)) { it / 10 } + fadeOut(tween(200))
            (rise togetherWith sink).using(null)
        },
        label = "new",
    ) { space ->
        val b = board
        if (space != null && b != null) {
            NewThreadScreen(
                app,
                b,
                space,
                name,
                onDismiss = { starting = null },
                onStarted = { request ->
                    if (app.link.desktopAtLeast(STARTED)) asked = request else before = b.threads.map { it.id }.toSet()
                },
                shared = app.nav.shared,
                onShared = { app.nav.shared = null },
            )
        }
    }
}

/** The computer runs short of memory, disk or CPU, so its agents may slow down. */
@Composable
private fun StrainStrip(s: Strain) {
    val h = LocalHues.current
    val gb = { b: Long -> "%.1f GB".format(b / 1073741824.0) }
    val text = listOfNotNull(
        s.memory?.let { "Memory is low: ${gb(it)} free." },
        s.disk?.let { "Disk is low: ${gb(it)} free." },
        s.cpu?.let { "CPU is at $it%." },
    ).joinToString(" ") + " Agents may slow down."
    Row(
        Modifier.fillMaxWidth().background(h.busy.copy(alpha = 0.12f)).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.ic_circle_alert), null, Modifier.size(14.dp), tint = h.busy)
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = h.text1, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/** Something another app shared is waiting for a thread to take it. */
@Composable
private fun SharedStrip(shared: Shared, onCancel: () -> Unit) {
    val h = LocalHues.current
    val what = when {
        shared.files.isEmpty() -> "the text you shared"
        shared.files.size == 1 -> "the file you shared"
        else -> "the ${shared.files.size} files you shared"
    }
    Row(
        Modifier.fillMaxWidth().background(h.waiting.copy(alpha = 0.12f)).padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "Pick a thread for $what, or start a new one.",
            Modifier.weight(1f).padding(vertical = 8.dp),
            style = MaterialTheme.typography.bodySmall,
            color = h.text1,
        )
        IconButton(onClick = onCancel) {
            Icon(painterResource(R.drawable.ic_x), "Don't send it", Modifier.size(16.dp), tint = h.text2)
        }
    }
}

/** One chip per space with threads, and All: tapping one narrows the list to it. */
@Composable
private fun Filters(spaces: List<BoardSpace>, only: Long?, onFilter: (Long?) -> Unit) {
    val h = LocalHues.current
    val host = LocalView.current
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val chip = @Composable { space: BoardSpace? ->
            val on = space?.id == only
            Row(
                Modifier
                    .height(32.dp)
                    .clip(RoundedCornerShape(50))
                    .background(h.ink(if (on) 0.12f else 0.05f))
                    .clickableQuiet {
                        host.feel(Feel.Tick)
                        onFilter(space?.id.takeIf { !on })
                    }
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                if (space != null) SpaceTag(space, 15.dp)
                Text(
                    space?.name ?: "All",
                    style = MaterialTheme.typography.labelLarge,
                    color = if (on) h.text1 else h.text2,
                    maxLines = 1,
                )
            }
        }
        chip(null)
        for (s in spaces) chip(s)
    }
}

@Composable
private fun Waiting(conn: Conn) {
    val h = LocalHues.current
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        if (conn !is Conn.Denied) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp, color = h.text3)
        Spacer(Modifier.height(16.dp))
        Text(
            when (conn) {
                is Conn.Denied -> "Pair this phone again from Settings."
                is Conn.Offline -> "Open HyprSpace on your computer and switch on Settings, Phone. The app keeps trying."
                else -> "Getting your threads."
            },
            style = MaterialTheme.typography.bodyMedium,
            color = h.text2,
        )
    }
}

private const val SNOOZE = "0.24.12"
private const val PINS = "0.24.14"

private sealed interface Row {
    val key: String
    data class Thread(val thread: BoardThread, val space: BoardSpace?, val shelved: Boolean) : Row { override val key = "t${thread.id}" }
    data class Child(val thread: BoardThread, val last: Boolean) : Row { override val key = "t${thread.id}" }
    data class Shelf(val name: String, val count: Int, val open: Boolean) : Row { override val key = "shelf$name" }
    data object Empty : Row { override val key = "empty" }
    data object Filters : Row { override val key = "filters" }
}

/**
 * The desktop sidebar's rows: every thread at work in its place (new ones on top, none moved by
 * activity), then the Snoozed and Settled shelves, most recently active first.
 */
@Composable
private fun Threads(
    b: Board,
    list: LazyListState,
    notes: Notes,
    filters: List<BoardSpace>,
    only: Long?,
    onFilter: (Long?) -> Unit,
    current: Long?,
    searching: Boolean,
    onOpen: (Long) -> Unit,
    onSettle: (Long, Boolean) -> Boolean,
    onSnooze: ((Long, SnoozeUntil) -> Boolean)?,
    onPin: ((Long, Boolean) -> Boolean)?,
    undo: (String, () -> Unit) -> Unit,
) {
    val h = LocalHues.current
    var snoozedOpen by rememberSaveable { mutableStateOf(false) }
    var settledOpen by rememberSaveable { mutableStateOf(false) }
    // swiped away, until the computer's board catches up
    val gone = remember { mutableStateMapOf<Long, Shelf>() }
    val resets = remember { mutableStateMapOf<Long, Int>() }
    var snoozing by remember { mutableStateOf<BoardThread?>(null) }
    var holding by remember { mutableStateOf<Row.Thread?>(null) }
    val scope = rememberCoroutineScope()
    val host = LocalView.current
    LaunchedEffect(b) {
        val now = b.threads.associate { it.id to it.shelf }
        gone.keys.filter { now[it] != gone[it] }.forEach { gone.remove(it) }
    }
    fun hide(t: BoardThread) {
        gone[t.id] = t.shelf
        scope.launch {
            delay(4_000)
            gone.remove(t.id)
        }
    }
    val spaces = b.spaces.associateBy { it.id }
    val shown = b.threads.filter { it.id !in gone }
    val rows = buildList {
        if (filters.isNotEmpty()) add(Row.Filters)
        val active = shown.filter { it.shelf == Shelf.Active }.sortedByDescending { it.rank }
        if (active.isEmpty()) add(Row.Empty)
        // a delegated thread stays under the thread that sent it
        val ids = active.map { it.id }.toSet()
        active.filter { it.parent == null || it.parent !in ids }.forEach { p ->
            add(Row.Thread(p, spaces[p.space], false))
            val kids = active.filter { it.parent == p.id }
            kids.forEachIndexed { i, k -> add(Row.Child(k, i == kids.lastIndex)) }
        }
        val snoozed = shown.filter { it.shelf == Shelf.Snoozed }.sortedByDescending { it.touched }
        if (snoozed.isNotEmpty()) {
            add(Row.Shelf("Snoozed", snoozed.size, snoozedOpen))
            if (snoozedOpen || searching) snoozed.forEach { add(Row.Thread(it, spaces[it.space], true)) }
        }
        val settled = shown.filter { it.shelf == Shelf.Settled }.sortedByDescending { it.touched }
        if (settled.isNotEmpty()) {
            add(Row.Shelf("Settled", settled.size, settledOpen))
            if (settledOpen || searching) settled.forEach { add(Row.Thread(it, spaces[it.space], true)) }
        }
    }
    fun settle(t: BoardThread) {
        if (host.felt(onSettle(t.id, true))) {
            hide(t)
            undo("Settled") { onSettle(t.id, false) }
        } else {
            resets[t.id] = (resets[t.id] ?: 0) + 1
        }
    }
    fun bringBack(t: BoardThread) {
        if (host.felt(onSettle(t.id, false))) hide(t) else resets[t.id] = (resets[t.id] ?: 0) + 1
    }
    val now = ticking(b.threads.any { it.since != null || it.waiting != null })
    LazyColumn(Modifier.fillMaxSize().clipToBounds(), state = list, contentPadding = PaddingValues(top = 4.dp, bottom = 110.dp)) {
        items(rows, key = { it.key }) { r ->
            when (r) {
                Row.Filters -> Filters(filters, only, onFilter)
                is Row.Thread -> {
                    val t = r.thread
                    val right = if (r.shelved) {
                        Swipe("Bring back", R.drawable.ic_archive_restore, h.accent) { bringBack(t) }
                    } else {
                        Swipe("Settle", R.drawable.ic_archive, h.ok) { settle(t) }
                    }
                    val left = if (!r.shelved && onSnooze != null) {
                        Swipe("Snooze", R.drawable.ic_clock, h.busy) { snoozing = t }
                    } else {
                        null
                    }
                    SwipeRow(left, right, resets[t.id] ?: 0, Modifier.animateItem()) {
                        ThreadRow(t, r.space, r.shelved, notes.unread(t), now, t.id == current, onOpen) { holding = r }
                    }
                }
                is Row.Child -> Box(Modifier.animateItem()) {
                    ChildRow(r.thread, r.last, now, r.thread.id == current, onOpen)
                }
                is Row.Shelf -> Box(Modifier.animateItem()) {
                    ShelfHeader(r) {
                        host.feel(Feel.Tick)
                        if (r.name == "Snoozed") snoozedOpen = !snoozedOpen else settledOpen = !settledOpen
                    }
                }
                Row.Empty -> Text(
                    if (searching) "No threads match." else "No threads at work. Start one with New thread.",
                    Modifier.animateItem().padding(horizontal = 20.dp, vertical = 16.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = LocalHues.current.text3,
                )
            }
        }
    }

    holding?.let { r ->
        val t = r.thread
        val close = { holding = null }
        val read = if (notes.unread(t)) {
            Action("Mark read", R.drawable.ic_check) { close(); host.feel(Feel.Tick); notes.markRead(t) }
        } else {
            Action("Mark unread", R.drawable.ic_circle_dot) { close(); host.feel(Feel.Tick); notes.markUnread(t.id) }
        }
        val actions = if (r.shelved) {
            listOf(read, Action("Bring back", R.drawable.ic_archive_restore) { close(); bringBack(t) })
        } else {
            listOfNotNull(
                read,
                onPin?.let {
                    if (t.pinned) {
                        Action("Unpin", R.drawable.ic_pin_off) { close(); host.felt(it(t.id, false)) }
                    } else {
                        Action("Pin to top", R.drawable.ic_pin) { close(); host.felt(it(t.id, true)) }
                    }
                },
                onSnooze?.let { Action("Snooze", R.drawable.ic_clock) { close(); snoozing = t } },
                Action("Settle", R.drawable.ic_archive) { close(); settle(t) },
            )
        }
        ThreadSheet(t, r.space, actions, close)
    }

    snoozing?.let { t ->
        val working = t.status == BoardStatus.Working || t.status == BoardStatus.Waiting
        SnoozeSheet(
            working,
            onPick = { until, label ->
                snoozing = null
                if (host.felt(onSnooze?.invoke(t.id, until) == true)) {
                    hide(t)
                    undo("Snoozed until $label") { onSettle(t.id, false) }
                } else {
                    resets[t.id] = (resets[t.id] ?: 0) + 1
                }
            },
            onDismiss = {
                snoozing = null
                resets[t.id] = (resets[t.id] ?: 0) + 1
            },
        )
    }
}

/** A delegated thread under its parent: one line on a guide, with who runs it and how it went. */
@Composable
private fun ChildRow(t: BoardThread, last: Boolean, now: Long, selected: Boolean, onOpen: (Long) -> Unit) {
    val h = LocalHues.current
    val line = h.ink(0.1f)
    Row(
        Modifier
            .fillMaxWidth()
            .height(40.dp)
            .padding(horizontal = 8.dp)
            .drawBehind {
                val x = 20.dp.toPx()
                val mid = size.height / 2
                val w = 1.dp.toPx()
                drawLine(line, Offset(x, 0f), Offset(x, if (last) mid else size.height), w)
                drawLine(line, Offset(x, mid), Offset(x + 8.dp.toPx(), mid), w)
            }
            .padding(start = 30.dp)
            .clip(RoundedCornerShape(10.dp))
            .background(if (selected) h.ink(0.07f) else h.ink(0f))
            .clickableQuiet { onOpen(t.id) }
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AgentMark(t.agent, 13.dp)
        Spacer(Modifier.width(9.dp))
        Text(
            t.title.ifBlank { "Delegated thread" },
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodyMedium,
            color = h.text1,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.width(8.dp))
        val since = t.since
        when {
            t.status == BoardStatus.Waiting -> Text("Needs you", style = MaterialTheme.typography.bodySmall, color = h.waiting)
            t.status == BoardStatus.Failed -> Text("Failed", style = MaterialTheme.typography.bodySmall, color = h.error)
            since != null -> Text(elapsed((now - since) / 1000), fontFamily = Mono, fontSize = 11.sp, fontWeight = FontWeight.Medium, color = h.busy)
            t.waiting != null -> WaitingOn(t.waiting, now)
            t.touched > 0 -> Text(ago(t.touched, now), style = MaterialTheme.typography.bodySmall, color = h.text3)
        }
        if (t.status == BoardStatus.Done) {
            Spacer(Modifier.width(6.dp))
            StatusMark(t.status)
        }
    }
}

/** The run ended but background work it started still runs, as the desktop's sidebar says it. */
@Composable
private fun WaitingOn(since: Long, now: Long) {
    val h = LocalHues.current
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Icon(painterResource(R.drawable.ic_clock), null, Modifier.size(12.dp), tint = h.text2)
        Text("Waiting", style = MaterialTheme.typography.bodySmall, fontWeight = FontWeight.Medium, color = h.text2)
        Text(elapsed(((now - since) / 1000).coerceAtLeast(0)), fontFamily = Mono, fontSize = 11.sp, color = h.text2)
    }
}

@Composable
private fun ShelfHeader(r: Row.Shelf, onToggle: () -> Unit) {
    val h = LocalHues.current
    Row(
        Modifier.fillMaxWidth().clickableQuiet(onToggle).padding(horizontal = 20.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("${r.name}  ${r.count}", style = MaterialTheme.typography.labelLarge, color = h.text3)
        Spacer(Modifier.width(10.dp))
        HorizontalDivider(Modifier.weight(1f), color = h.border1)
        Spacer(Modifier.width(10.dp))
        Icon(
            painterResource(if (r.open) R.drawable.ic_chevron_up else R.drawable.ic_chevron_down),
            null,
            Modifier.size(16.dp),
            tint = h.text3,
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ThreadRow(
    t: BoardThread,
    space: BoardSpace?,
    shelved: Boolean,
    unread: Boolean,
    now: Long,
    selected: Boolean,
    onOpen: (Long) -> Unit,
    onHold: () -> Unit,
) {
    val h = LocalHues.current
    val waiting = t.status == BoardStatus.Waiting
    // the desktop sidebar's rule: a thread that needs nothing from you reads quieter
    val recede = !selected && !unread && !waiting && t.status != BoardStatus.Failed
    val press = remember { MutableInteractionSource() }
    val down by press.collectIsPressedAsState()
    val squeeze by animateFloatAsState(if (down) 0.97f else 1f, spring(stiffness = Spring.StiffnessMedium), label = "press")
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = 8.dp, vertical = 2.dp)
            .graphicsLayer { scaleX = squeeze; scaleY = squeeze }
            .clip(RoundedCornerShape(12.dp))
            .background(h.canvas)
            .background(if (waiting) h.waiting.copy(alpha = 0.07f) else h.canvas)
            .background(if (selected) h.ink(0.07f) else h.ink(0f))
            // the long press buzzes on its own
            .combinedClickable(press, ripple(), onClick = { onOpen(t.id) }, onLongClick = onHold)
            .padding(horizontal = 12.dp, vertical = 10.dp)
            .alpha(if (shelved) 0.6f else 1f),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (space != null) {
                SpaceTag(space, 16.dp)
                Spacer(Modifier.width(7.dp))
                Text(space.name, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = h.text3, maxLines = 1, overflow = TextOverflow.Ellipsis)
            } else {
                Spacer(Modifier.weight(1f))
            }
            if (t.pinned && !shelved) {
                Icon(painterResource(R.drawable.ic_pin), "Pinned", Modifier.padding(end = 6.dp).size(12.dp), tint = h.text3)
            }
            val since = t.since
            if (since != null) {
                Text(elapsed((now - since) / 1000), fontFamily = Mono, fontSize = 11.sp, fontWeight = FontWeight.Medium, color = h.busy)
            } else if (t.waiting != null) {
                WaitingOn(t.waiting, now)
            } else if (t.touched > 0) {
                Text(ago(t.touched, now), style = MaterialTheme.typography.bodySmall, color = h.text3)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                t.title.ifBlank { "New thread" },
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = if (recede) FontWeight.Normal else FontWeight.Medium,
                color = if (recede) h.text1.copy(alpha = 0.75f) else h.text1,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.width(8.dp))
            when {
                // a finished thread keeps its check only until it's read, as on the desktop
                t.status == BoardStatus.Done -> if (unread) StatusMark(t.status)
                unread && t.status == BoardStatus.Idle -> Box(Modifier.size(8.dp).clip(CircleShape).background(h.accent))
                else -> StatusMark(t.status)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            AgentMark(t.agent, 12.dp)
            val doing = t.doing?.takeIf { t.status != BoardStatus.Idle }
            if (doing != null) {
                Text(
                    doing,
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (waiting) h.waiting else h.text2,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            } else {
                Icon(
                    painterResource(if (t.branch) R.drawable.ic_git_branch else R.drawable.ic_folder),
                    null,
                    Modifier.size(11.dp),
                    tint = h.text3,
                )
                Text(
                    t.place,
                    Modifier.weight(1f),
                    fontFamily = Mono,
                    fontSize = 11.sp,
                    color = h.text3,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            t.pr?.let { PrBadge(it) }
            if (doing == null) t.model?.takeIf { t.agent != null }?.let { Pill(it) }
        }
    }
}

/** The desktop sidebar's pull request badge: its state, number, and a dot while checks fail or run. */
@Composable
private fun PrBadge(pr: Pr) {
    val h = LocalHues.current
    val uri = LocalUriHandler.current
    val open = pr.state == PrState.Open || pr.state == PrState.Draft
    val (glyph, tint) = when (pr.state) {
        PrState.Open -> R.drawable.ic_git_pull_request to h.ok
        PrState.Draft -> R.drawable.ic_git_pull_request to h.text3
        PrState.Merged -> R.drawable.ic_git_merge to h.text3
        PrState.Closed -> R.drawable.ic_git_pull_request_closed to h.text3
    }
    val dot = when (pr.checks) {
        Checks.Failing -> h.error
        Checks.Pending -> h.busy
        else -> null
    }?.takeIf { open }
    val reviewed = when (pr.review) {
        Review.Approved -> R.drawable.ic_check to h.ok
        Review.ChangesRequested -> R.drawable.ic_x to h.error
        else -> null
    }?.takeIf { open }
    Row(
        Modifier
            .clip(RoundedCornerShape(50))
            .background(h.ink(0.06f))
            .clickable { runCatching { uri.openUri(pr.url) } }
            .padding(horizontal = 6.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Icon(painterResource(glyph), null, Modifier.size(11.dp), tint = tint)
        Text("#${pr.number}", fontFamily = Mono, fontSize = 11.sp, color = tint)
        if (reviewed != null) Icon(painterResource(reviewed.first), null, Modifier.size(10.dp), tint = reviewed.second)
        if (dot != null) Box(Modifier.size(5.dp).clip(CircleShape).background(dot))
    }
}
