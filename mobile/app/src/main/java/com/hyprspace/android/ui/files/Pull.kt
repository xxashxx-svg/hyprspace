// The branch's pull request, under the changes: open one, read its checks, mark a draft ready,
// run failed checks again, or merge it. The computer does each with its own `gh`.

package com.hyprspace.android.ui.files

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.hyprspace.android.net.Checks
import com.hyprspace.android.net.MergeMethod
import com.hyprspace.android.net.Pr
import com.hyprspace.android.net.PrAction
import com.hyprspace.android.net.PrDefaults
import com.hyprspace.android.net.PrDetail
import com.hyprspace.android.net.PrState
import com.hyprspace.android.net.Review
import com.hyprspace.android.ui.LocalHues
import com.hyprspace.android.ui.clickableQuiet

/** What the card is doing besides showing the pull request. */
internal sealed interface Pulling {
    data object Idle : Pulling
    data object Asking : Pulling
    data class Writing(val defaults: PrDefaults) : Pulling
    data object Working : Pulling
}

internal fun summary(pr: Pr): String {
    val state = when (pr.state) {
        PrState.Draft -> "Draft"
        PrState.Open -> "Open"
        PrState.Merged -> "Merged"
        PrState.Closed -> "Closed"
    }
    val checks = when (pr.checks) {
        Checks.Passing -> "checks pass"
        Checks.Failing -> "checks fail"
        Checks.Pending -> "checks running"
        Checks.None -> null
    }
    val review = when (pr.review) {
        Review.Approved -> "approved"
        Review.ChangesRequested -> "changes asked"
        Review.Required -> "review needed"
        Review.None -> null
    }
    return listOfNotNull(state, checks, review).joinToString(", ")
}

@Composable
internal fun PullCard(
    pr: Pr?,
    detail: PrDetail?,
    state: Pulling,
    onAsk: () -> Unit,
    onCancel: () -> Unit,
    onCreate: (title: String, defaults: PrDefaults, draft: Boolean) -> Unit,
    onAct: (PrAction) -> Unit,
) {
    val h = LocalHues.current
    val busy = state == Pulling.Working || state == Pulling.Asking
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 12.dp).padding(top = 12.dp).clip(RoundedCornerShape(20.dp)).background(h.ink(0.06f)).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        when {
            pr != null -> Shown(pr, detail, busy, onAct)
            state is Pulling.Writing -> Draft(state.defaults, onCancel, onCreate)
            else -> Action(if (busy) "Asking GitHub" else "Open a pull request", busy, Modifier.fillMaxWidth(), primary = false, onClick = onAsk)
        }
    }
}

@Composable
private fun Shown(pr: Pr, detail: PrDetail?, busy: Boolean, onAct: (PrAction) -> Unit) {
    val h = LocalHues.current
    var merging by remember(pr.number) { mutableStateOf(false) }
    var method by remember(pr.number) { mutableStateOf<MergeMethod?>(null) }
    Column(Modifier.padding(horizontal = 4.dp)) {
        Text("#${pr.number} ${pr.title}", style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = h.text1, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(summary(pr), style = MaterialTheme.typography.bodySmall, color = h.text3)
    }
    val open = pr.state == PrState.Open || pr.state == PrState.Draft
    if (!open) return
    detail?.checks?.take(8)?.forEach { c ->
        Row(Modifier.padding(horizontal = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val (mark, tint) = when (c.state) {
                Checks.Passing -> "pass" to h.ok
                Checks.Failing -> "fail" to h.error
                Checks.Pending -> "runs" to h.busy
                Checks.None -> "none" to h.text3
            }
            Text(mark, style = MaterialTheme.typography.bodySmall, color = tint)
            Text(c.name, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = h.text2, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
    val methods = detail?.methods.orEmpty()
    if (merging) {
        val picked = method ?: methods.firstOrNull() ?: MergeMethod.Squash
        Text("Merge #${pr.number} into ${pr.base.ifEmpty { "its base" }}?", Modifier.padding(horizontal = 4.dp), style = MaterialTheme.typography.bodyMedium, color = h.text1)
        if (methods.size > 1) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                for (m in methods) {
                    val on = m == picked
                    Text(
                        m.label,
                        Modifier.clip(RoundedCornerShape(8.dp)).background(if (on) h.surface3 else h.ink(0.05f)).clickableQuiet { method = m }.padding(horizontal = 12.dp, vertical = 7.dp),
                        style = MaterialTheme.typography.labelLarge,
                        color = if (on) h.text1 else h.text2,
                    )
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Action("Cancel", false, Modifier.weight(1f), primary = false) { merging = false }
            Action("Merge now", busy, Modifier.weight(1f)) {
                merging = false
                onAct(PrAction.Merge(picked, deleteBranch = false))
            }
        }
        return
    }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (pr.checks == Checks.Failing) {
            Action("Run failed checks", busy, Modifier.weight(1f), primary = false) { onAct(PrAction.RerunFailed) }
        }
        if (pr.state == PrState.Draft) {
            Action("Mark ready", busy, Modifier.weight(1f)) { onAct(PrAction.Ready) }
        } else {
            Action("Merge", busy, Modifier.weight(1f)) { merging = true }
        }
    }
}

@Composable
private fun Draft(defaults: PrDefaults, onCancel: () -> Unit, onCreate: (String, PrDefaults, Boolean) -> Unit) {
    val h = LocalHues.current
    var title by remember(defaults) { mutableStateOf(defaults.title) }
    Text("${defaults.head} into ${defaults.base}", Modifier.padding(horizontal = 4.dp), style = MaterialTheme.typography.bodySmall, color = h.text3)
    Box(Modifier.fillMaxWidth().padding(horizontal = 4.dp)) {
        if (title.isEmpty()) Text("Title", style = MaterialTheme.typography.bodyLarge, color = h.text3)
        BasicTextField(
            value = title,
            onValueChange = { title = it },
            textStyle = MaterialTheme.typography.bodyLarge.copy(color = h.text1),
            cursorBrush = SolidColor(h.accent),
            modifier = Modifier.fillMaxWidth(),
        )
    }
    val ok = title.isNotBlank()
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Action("Cancel", false, Modifier.weight(1f), primary = false, onClick = onCancel)
        Action("Draft", false, Modifier.weight(1f), enabled = ok, primary = false) { onCreate(title.trim(), defaults, true) }
        Action("Create", false, Modifier.weight(1f), enabled = ok) { onCreate(title.trim(), defaults, false) }
    }
}
