package com.hyprspace.android.model

private const val EXCERPT = 200

/** A reply as the strip over the box shows it and the next message quotes it, cut as the desktop cuts it. */
fun excerpt(reply: String): String {
    val flat = reply.lines()
        .map { it.trim().trimStart('#', '-', '*', '>', ' ') }
        .filter { it.isNotEmpty() && !it.startsWith("```") }
        .joinToString(" ")
        .replace("*", "")
        .replace("`", "")
        .take(240)
    if (flat.length <= EXCERPT) return flat
    val cut = flat.lastIndexOf(' ', EXCERPT - 1).takeIf { it > EXCERPT / 2 } ?: EXCERPT
    return flat.substring(0, cut).trimEnd() + "…"
}

/** The message as sent while replying: the reply quoted on top, as the desktop sends it. */
fun withReply(said: String?, text: String): String {
    if (said == null) return text
    val quote = said.trim().lines().joinToString("\n") { "> $it".trimEnd() }
    return "$quote\n\n$text"
}
