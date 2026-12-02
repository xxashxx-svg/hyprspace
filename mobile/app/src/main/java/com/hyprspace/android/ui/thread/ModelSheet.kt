package com.hyprspace.android.ui.thread

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.hyprspace.android.R
import com.hyprspace.android.net.Agent
import com.hyprspace.android.net.AgentCatalog
import com.hyprspace.android.net.ModelInfo
import com.hyprspace.android.ui.AgentMark
import com.hyprspace.android.ui.Feel
import com.hyprspace.android.ui.LocalHues
import com.hyprspace.android.ui.clickableQuiet
import com.hyprspace.android.ui.feel

@Composable
fun ModelChip(agent: Agent?, label: String, effort: String, enabled: Boolean, compact: Boolean = false, onClick: () -> Unit) {
    val h = LocalHues.current
    Row(
        Modifier
            .widthIn(max = 220.dp)
            .clip(RoundedCornerShape(10.dp))
            .then(if (enabled) Modifier.clickableQuiet(onClick) else Modifier)
            .alpha(if (enabled) 1f else 0.5f)
            .padding(horizontal = 8.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        AgentMark(agent, if (compact) 16.dp else 13.dp)
        if (!compact) {
            Text(label, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.Medium, color = h.text1, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (effort.isNotEmpty()) Text(effortLabel(effort), style = MaterialTheme.typography.labelLarge, color = h.text3, maxLines = 1)
        }
        Icon(painterResource(R.drawable.ic_chevron_down), null, Modifier.size(14.dp), tint = h.text3)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModelSheet(
    catalog: AgentCatalog?,
    model: String,
    effort: String,
    onPick: (String, String) -> Unit,
    onDismiss: () -> Unit,
    note: String = "Applies from your next message.",
    top: (@Composable () -> Unit)? = null,
    bottom: (@Composable () -> Unit)? = null,
) {
    val h = LocalHues.current
    var picked by remember(catalog?.agent) { mutableStateOf(model.substringBefore('[')) }
    var level by remember(catalog?.agent) { mutableStateOf(effort) }
    var query by remember(catalog?.agent) { mutableStateOf("") }
    val host = LocalView.current
    fun pick(m: String, e: String) {
        picked = m
        level = e
        onPick(m, e)
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = h.surface2,
    ) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text("Model", style = MaterialTheme.typography.titleLarge, color = h.text1)
            top?.invoke()
            if (catalog != null && catalog.models.size > 6) ModelSearch(query) { query = it }
            if (catalog != null) Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(h.ink(0.04f)).padding(4.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                val shown = catalog.modelOr(picked)
                val q = query.trim()
                val found = catalog.models.filter {
                    it.id.isNotEmpty() && (q.isEmpty() || it.label.contains(q, ignoreCase = true) || it.id.contains(q, ignoreCase = true))
                }
                if (found.isEmpty()) Text("No models match", Modifier.padding(12.dp), style = MaterialTheme.typography.bodyMedium, color = h.text3)
                for (m in found) {
                    ModelRow(m, m.id == shown) { host.feel(Feel.Tick); pick(m.id, level.takeIf { it in catalog.effortsFor(m.id) } ?: "") }
                }
            }
            val shown = catalog?.modelOr(picked) ?: picked
            val efforts = catalog?.effortsFor(shown).orEmpty()
            if (efforts.isNotEmpty()) {
                EffortSlider(efforts, catalog?.effortOr(shown, level) ?: level, null) { pick(shown, it) }
            }
            bottom?.invoke()
            if (note.isNotEmpty()) Text(note, style = MaterialTheme.typography.bodySmall, color = h.text3)
            Spacer(Modifier.height(8.dp))
        }
    }
}

@Composable
private fun ModelSearch(query: String, onQuery: (String) -> Unit) {
    val h = LocalHues.current
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(h.ink(0.04f)).padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.ic_search), null, Modifier.size(16.dp), tint = h.text3)
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text("Search models", style = MaterialTheme.typography.bodyLarge, color = h.text3)
            BasicTextField(
                value = query,
                onValueChange = onQuery,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = h.text1),
                cursorBrush = SolidColor(h.accent),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (query.isNotEmpty()) {
            Icon(painterResource(R.drawable.ic_x), "Clear", Modifier.size(16.dp).clickableQuiet { onQuery("") }, tint = h.text3)
        }
    }
}

@Composable
private fun ModelRow(m: ModelInfo, on: Boolean, onClick: () -> Unit) {
    val note = m.note?.trim().orEmpty()
    PickRow(m.label, note, on, badge = note.isNotEmpty() && note.length <= 14 && m.id.isNotEmpty(), onClick)
}

/** A row in a sheet's list of choices, with its note under it or, when short, beside it. */
@Composable
internal fun PickRow(label: String, note: String, on: Boolean, badge: Boolean = false, onClick: () -> Unit) {
    val h = LocalHues.current
    val fill by animateColorAsState(if (on) h.accent.copy(alpha = 0.13f) else Color.Transparent, label = "pick")
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(fill)
            .clickableQuiet(onClick)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    label,
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium,
                    color = h.text1,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (badge) {
                    Text(
                        note,
                        Modifier.clip(RoundedCornerShape(50)).background(h.ink(0.07f)).padding(horizontal = 7.dp, vertical = 1.dp),
                        style = MaterialTheme.typography.labelSmall,
                        color = h.text2,
                        maxLines = 1,
                    )
                }
            }
            if (note.isNotEmpty() && !badge) {
                Text(note, style = MaterialTheme.typography.bodySmall, color = h.text3, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        Icon(
            painterResource(R.drawable.ic_check),
            if (on) "Current" else null,
            Modifier.padding(start = 10.dp).size(18.dp).alpha(if (on) 1f else 0f),
            tint = h.accent,
        )
    }
}

/** Fast mode, for a thread whose model has one. */
@Composable
fun FastToggle(on: Boolean, onChange: (Boolean) -> Unit) {
    val h = LocalHues.current
    val host = LocalView.current
    var shown by remember(on) { mutableStateOf(on) }
    val flip = { to: Boolean ->
        host.feel(if (to) Feel.On else Feel.Off)
        shown = to
        onChange(to)
    }
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(h.ink(0.04f))
            .clickableQuiet { flip(!shown) }
            .padding(start = 16.dp, end = 12.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.ic_zap), null, Modifier.size(16.dp), tint = h.text2)
        Text("Fast mode", Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = h.text1)
        Switch(
            checked = shown,
            onCheckedChange = flip,
            colors = SwitchDefaults.colors(
                checkedTrackColor = h.accent,
                checkedThumbColor = h.onAccent,
                uncheckedTrackColor = h.surface3,
                uncheckedThumbColor = h.text3,
                uncheckedBorderColor = h.border2,
            ),
        )
    }
}
