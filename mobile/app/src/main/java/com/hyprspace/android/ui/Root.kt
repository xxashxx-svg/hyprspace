package com.hyprspace.android.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.hyprspace.android.App
import com.hyprspace.android.ui.files.FilesScreen
import com.hyprspace.android.ui.home.HomeScreen
import com.hyprspace.android.ui.pair.PairScreen
import com.hyprspace.android.ui.settings.SettingsScreen
import com.hyprspace.android.ui.thread.ThreadScreen

@Composable
fun HyprApp(app: App) {
    val saved by app.store.saved.collectAsStateWithLifecycle()
    val board by app.link.board.collectAsStateWithLifecycle()
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale * saved.textScale)) {
    HyprTheme(board?.theme ?: saved.theme) {
        val h = LocalHues.current
        val snack = remember { SnackbarHostState() }
        LaunchedEffect(Unit) { app.link.failures.collect { snack.showSnackbar(it) } }
        val paired = saved.desktops.isNotEmpty()
        BoxWithConstraints(Modifier.fillMaxSize().background(h.bg)) {
            val nav = app.nav
            val screen = nav.screen
            // a tablet or an unfolded phone keeps the threads beside the open one
            val wide = maxWidth >= 720.dp
            val home = @Composable { current: Long? ->
                HomeScreen(
                    app,
                    onOpen = { nav.go(Screen.Thread(it)) },
                    onSettings = { nav.go(Screen.Settings) },
                    onPair = { nav.go(Screen.Pair) },
                    current = current,
                )
            }
            val thread = @Composable { id: Long ->
                ThreadScreen(
                    app,
                    id,
                    onBack = { nav.back() },
                    onOpen = { nav.go(Screen.Thread(it)) },
                    onFiles = { nav.go(Screen.Files(id)) },
                )
            }
            val at = if (!paired) Screen.Pair else screen
            val main = { s: Screen -> wide && (s == Screen.Home || s is Screen.Thread) }
            val depth = { s: Screen ->
                when {
                    main(s) || s == Screen.Home -> 0
                    s is Screen.Files -> 2
                    else -> 1
                }
            }
            BackHandler(enabled = paired && at != Screen.Home) { nav.back() }
            AnimatedContent(
                at,
                Modifier.fillMaxSize(),
                transitionSpec = { push(depth(targetState) >= depth(initialState)) },
                contentKey = { if (main(it)) "main" else it },
                label = "screen",
            ) { s ->
                Box(Modifier.fillMaxSize().background(h.bg)) {
                    when (s) {
                        Screen.Pair -> PairScreen(app, onDone = { nav.link = null; nav.go(Screen.Home) }, onCancel = if (paired) ({ nav.back() }) else null)
                        is Screen.Files -> FilesScreen(app, s.thread, onBack = { nav.back() })
                        Screen.Settings -> SettingsScreen(app, onBack = { nav.back() }, onPair = { nav.go(Screen.Pair) })
                        else -> {
                            val open = (s as? Screen.Thread)?.id
                            if (wide) {
                                val shown = (screen as? Screen.Thread)?.id
                                Row(Modifier.fillMaxSize()) {
                                    Box(Modifier.width(380.dp).fillMaxHeight()) { home(shown) }
                                    Crossfade(shown, Modifier.weight(1f).fillMaxHeight().background(h.ink(0.02f)), tween(220), "pane") { id ->
                                        Box(Modifier.fillMaxSize()) {
                                            if (id != null) {
                                                thread(id)
                                            } else {
                                                Text(
                                                    "Pick a thread to see it here.",
                                                    Modifier.align(Alignment.Center).statusBarsPadding(),
                                                    style = MaterialTheme.typography.bodyLarge,
                                                    color = h.text3,
                                                )
                                            }
                                        }
                                    }
                                }
                            } else if (open != null) {
                                thread(open)
                            } else {
                                home(null)
                            }
                        }
                    }
                }
            }
            SnackbarHost(
                snack,
                Modifier.align(Alignment.BottomCenter).navigationBarsPadding().imePadding().padding(bottom = 72.dp),
            ) { data ->
                Snackbar(containerColor = h.surface3, contentColor = h.text1) { Text(data.visuals.message) }
            }
        }
    }
    }
}
