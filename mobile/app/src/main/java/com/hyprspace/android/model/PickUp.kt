package com.hyprspace.android.model

/** The note on a run the desktop closed on. The desktop writes the same words. */
const val CUT = "The app closed before this run finished."

private const val HEAD = "HyprSpace closed before your last run finished."
private const val UPDATE = " It restarted to install an update."
// what earlier desktops sent
private val BEFORE = listOf(
    "The app closed before your last run finished.",
    "HyprSpace restarted to install an update while you were working.",
)

/**
 * The line a message shows as when the desktop sent it to carry a run on after it restarted,
 * or null for one somebody wrote.
 */
fun pickedUp(text: String): String? = when {
    text.startsWith(HEAD + UPDATE) || text.startsWith(BEFORE[1]) -> "Picked up after HyprSpace updated"
    text.startsWith(HEAD) || text.startsWith(BEFORE[0]) -> "Picked up after HyprSpace restarted"
    else -> null
}
