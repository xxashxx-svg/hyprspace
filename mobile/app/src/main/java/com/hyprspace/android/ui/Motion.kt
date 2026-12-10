package com.hyprspace.android.ui

import androidx.compose.animation.ContentTransform
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.ui.unit.IntOffset

val Glide = CubicBezierEasing(0.2f, 0f, 0f, 1f)

/** A screen sliding in over the one before it, which drifts a quarter of the way the other way. */
fun push(forward: Boolean): ContentTransform {
    val spec = tween<IntOffset>(380, easing = Glide)
    return if (forward) {
        slideInHorizontally(spec) { it } togetherWith slideOutHorizontally(spec) { -it / 4 }
    } else {
        (slideInHorizontally(spec) { -it / 4 } togetherWith slideOutHorizontally(spec) { it }).apply {
            targetContentZIndex = -1f
        }
    }
}
