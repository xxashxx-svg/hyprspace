// What the phone and the desktop say to each other, mirrored from the desktop's
// crates/proto/src/phone.rs (and the run, journal and agent types it carries). A change there
// changes these too and moves PROTOCOL.

@file:OptIn(ExperimentalSerializationApi::class)

package com.hyprspace.android.net

import com.hyprspace.android.BuildConfig
import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive

const val PROTOCOL = 3

/** This build's version and the commit it came from: "0.24.4 (5321b19)". */
val APP: String =
    if (BuildConfig.COMMIT.isEmpty()) BuildConfig.VERSION_NAME else "${BuildConfig.VERSION_NAME} (${BuildConfig.COMMIT})"

val wire = Json {
    ignoreUnknownKeys = true
    classDiscriminator = "type"
    encodeDefaults = true
    explicitNulls = false
}

@Serializable
enum class Agent(val label: String) {
    @SerialName("claude") Claude("Claude"),
    @SerialName("codex") Codex("Codex"),
}

@Serializable
enum class Permission(val label: String, val about: String) {
    @SerialName("plan") Plan("Plan only", "Reads and plans. It changes nothing."),
    @SerialName("ask") Ask("Ask first", "Asks before every edit and command."),
    @SerialName("auto") Auto("Auto edit", "Edits files in the folder on its own. Asks before anything else."),
    @SerialName("bypass") Bypass("Full access", "Edits files and runs commands without asking."),
}

@Serializable
enum class Answer {
    @SerialName("allow") Allow,
    @SerialName("allowAlways") AllowAlways,
    @SerialName("deny") Deny,
}

@Serializable
enum class RunStatus {
    @SerialName("done") Done,
    @SerialName("interrupted") Interrupted,
    @SerialName("failed") Failed,
}

@Serializable
enum class ChangeKind {
    @SerialName("add") Add,
    @SerialName("update") Update,
    @SerialName("delete") Delete,
}

@Serializable
enum class Scheme {
    @SerialName("system") System,
    @SerialName("light") Light,
    @SerialName("dark") Dark,
}

// ---- phone to desktop ----

@Serializable
sealed interface Up {
    @Serializable @SerialName("hello")
    data class Hello(val token: String, val device: String, val protocol: Int = PROTOCOL, val app: String = APP) : Up

    @Serializable @SerialName("pair")
    data class Pair(val proof: String, val device: String, val protocol: Int = PROTOCOL, val app: String = APP) : Up

    @Serializable @SerialName("leave")
    data object Leave : Up

    @Serializable @SerialName("watch")
    data class Watch(val thread: Long, val tail: Int? = null) : Up

    @Serializable @SerialName("unwatch")
    data class Unwatch(val thread: Long) : Up

    @Serializable @SerialName("fit")
    data class Fit(val thread: Long, val cols: Int, val rows: Int) : Up

    @Serializable @SerialName("unfit")
    data class Unfit(val thread: Long) : Up

    @Serializable @SerialName("keys")
    data class Keys(val thread: Long, val text: String) : Up

    @Serializable @SerialName("paste")
    data class Paste(val thread: Long, val text: String) : Up

    @Serializable @SerialName("ask")
    data class Do(val ask: Ask) : Up

    @Serializable @SerialName("ping")
    data object Ping : Up

    @Serializable @SerialName("folders")
    data class Folders(val path: String = "") : Up

    @Serializable @SerialName("upload")
    data class Upload(val id: Long, val data: String, val name: String? = null) : Up

    /** An image or video a reply points at, by its path on the computer. */
    @Serializable @SerialName("fetch")
    data class Fetch(val id: Long, val path: String) : Up

    @Serializable @SerialName("folder")
    data class Folder(val cmd: FolderCmd) : Up
}

@Serializable
sealed interface Ask {
    @Serializable @SerialName("send")
    data class Send(val thread: Long, val text: String, val images: List<String> = emptyList()) : Ask

    /** [answers] carries a question's picks as (question, answer) pairs. */
    @Serializable @SerialName("approve")
    data class Approve(
        val thread: Long,
        val request: String,
        val answer: Answer,
        @EncodeDefault(EncodeDefault.Mode.NEVER) val answers: List<List<String>> = emptyList(),
    ) : Ask

    @Serializable @SerialName("interrupt")
    data class Interrupt(val thread: Long) : Ask

    @Serializable @SerialName("new")
    data class New(val space: Long, val start: NewThread, val folder: String? = null, val request: Long? = null) : Ask

    @Serializable @SerialName("settle")
    data class Settle(val thread: Long, val on: Boolean) : Ask

    @Serializable @SerialName("snooze")
    data class Snooze(val thread: Long, val until: SnoozeUntil) : Ask

    @Serializable @SerialName("model")
    data class Model(
        val thread: Long,
        val model: String,
        val effort: String,
        @EncodeDefault(EncodeDefault.Mode.NEVER) val fast: Boolean = false,
    ) : Ask

    @Serializable @SerialName("pin")
    data class Pin(val thread: Long, val on: Boolean) : Ask

    @Serializable @SerialName("rename")
    data class Rename(val thread: Long, val title: String) : Ask

    /** A new thread that keeps the first [keep] prompts of [thread] and their replies; [prompt] is the last kept one's words. */
    @Serializable @SerialName("fork")
    data class Fork(val thread: Long, val keep: Int, val prompt: String = "") : Ask

    @Serializable @SerialName("retitle")
    data class Retitle(val thread: Long) : Ask

    @Serializable @SerialName("permission")
    data class SetPermission(val thread: Long, val permission: Permission) : Ask

    /** Sends a queued message now: [index] finds it, and [text] checks it's still that one. */
    @Serializable @SerialName("steer")
    data class Steer(val thread: Long, val index: Int, val text: String) : Ask

    @Serializable @SerialName("unqueue")
    data class Unqueue(val thread: Long, val index: Int, val text: String) : Ask

    @Serializable @SerialName("stopTask")
    data class StopTask(val thread: Long, val task: String) : Ask
}

/** When a snoozed thread wakes: `time` at [at] (unix ms), or `done` when its turn ends. */
@Serializable
data class SnoozeUntil(val until: String, val at: Long? = null) {
    companion object {
        fun at(ms: Long) = SnoozeUntil("time", ms)
        val Done = SnoozeUntil("done")
    }
}

@Serializable
data class NewThread(
    val agent: Agent?,
    val model: String,
    val effort: String,
    val permission: Permission,
    val terminal: Boolean,
    val prompt: String,
    @EncodeDefault(EncodeDefault.Mode.NEVER) val images: List<String> = emptyList(),
)

// ---- desktop to phone ----

@Serializable
sealed interface Down {
    @Serializable @SerialName("welcome")
    data class Welcome(val desktop: String, val version: String, val token: String? = null, val proof: String? = null, val far: String? = null) : Down

    @Serializable @SerialName("denied")
    data class Denied(val message: String, val forget: Boolean = false) : Down

    @Serializable @SerialName("board")
    data class BoardMsg(val board: Board) : Down

    @Serializable @SerialName("transcript")
    data class Transcript(
        val thread: Long,
        val entries: List<Entry>,
        val reset: Boolean,
        @EncodeDefault(EncodeDefault.Mode.NEVER) val before: Int = 0,
    ) : Down

    @Serializable @SerialName("term")
    data class Term(val frame: TermFrame) : Down

    @Serializable @SerialName("failed")
    data class Failed(val thread: Long? = null, val message: String) : Down

    @Serializable @SerialName("note")
    data class Note(val thread: Long, val message: String) : Down

    @Serializable @SerialName("commands")
    data class Commands(val list: List<Slash>) : Down

    @Serializable @SerialName("pong")
    data object Pong : Down

    @Serializable @SerialName("folders")
    data class Folders(val path: String, val parent: String? = null, val dirs: List<String> = emptyList()) : Down

    @Serializable @SerialName("uploaded")
    data class Uploaded(val id: Long, val path: String? = null, val error: String? = null) : Down

    /** A [Up.Fetch] answered: a `/media/` link on the computer's port, good for an hour. */
    @Serializable @SerialName("fetched")
    data class Fetched(val id: Long, val url: String? = null, val error: String? = null) : Down

    @Serializable @SerialName("folder")
    data class Folder(val event: FolderEvt) : Down

    /** The thread an [Ask.New] with a request made. */
    @Serializable @SerialName("started")
    data class Started(val request: Long, val thread: Long) : Down
}

/** What the phone may ask about a thread's folder: read it, and work its git. */
@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("op")
sealed interface FolderCmd {
    @Serializable @SerialName("listDir")
    data class ListDir(val path: String) : FolderCmd

    @Serializable @SerialName("readFile")
    data class ReadFile(val path: String) : FolderCmd

    @Serializable @SerialName("gitStatus")
    data class GitStatus(val cwd: String) : FolderCmd

    /** One file's working tree diff, [path] relative to the repo. */
    @Serializable @SerialName("diff")
    data class Diff(val cwd: String, val path: String) : FolderCmd

    /** Every file when [path] is empty. */
    @Serializable @SerialName("stage")
    data class Stage(val cwd: String, val path: String, val stage: Boolean) : FolderCmd

    /** With [stageAll], everything changed goes in, staged first in the same step. */
    @Serializable @SerialName("commit")
    data class Commit(val cwd: String, val message: String, val push: Boolean, val stageAll: Boolean = false) : FolderCmd

    @Serializable @SerialName("push")
    data class Push(val cwd: String) : FolderCmd

    /** What a new pull request for the branch would start with. */
    @Serializable @SerialName("prDefaults")
    data class PrDefaults(val cwd: String) : FolderCmd

    /** Pushes the branch and opens a pull request for it. */
    @Serializable @SerialName("createPr")
    data class CreatePr(val cwd: String, val title: String, val body: String, val base: String, val draft: Boolean) : FolderCmd

    /** One pull request's checks and the ways it can merge. */
    @Serializable @SerialName("prDetail")
    data class PrDetail(val cwd: String, val number: Long) : FolderCmd

    @Serializable @SerialName("pr")
    data class Pr(val cwd: String, val number: Long, val action: PrAction) : FolderCmd
}

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("do")
sealed interface PrAction {
    /** [deleteBranch] removes the branch on GitHub, never the one on the computer. */
    @Serializable @SerialName("merge")
    data class Merge(val method: MergeMethod, val deleteBranch: Boolean) : PrAction

    @Serializable @SerialName("ready")
    data object Ready : PrAction

    @Serializable @SerialName("rerunFailed")
    data object RerunFailed : PrAction
}

@Serializable
enum class MergeMethod(val label: String) {
    @SerialName("squash") Squash("Squash"),
    @SerialName("merge") Merge("Merge commit"),
    @SerialName("rebase") Rebase("Rebase"),
}

@Serializable
data class PrCheck(val name: String = "", val state: Checks = Checks.None, val url: String = "")

@Serializable
data class PrDetail(val checks: List<PrCheck> = emptyList(), val methods: List<MergeMethod> = emptyList())

@Serializable
data class PrDefaults(
    val head: String = "",
    val base: String = "",
    val title: String = "",
    val body: String = "",
    val branches: List<String> = emptyList(),
    val pushed: Boolean = false,
    val onDefault: Boolean = false,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("op")
sealed interface FolderEvt {
    @Serializable @SerialName("dir")
    data class Dir(val path: String, val entries: Outcome<List<DirEntry>>) : FolderEvt

    @Serializable @SerialName("file")
    data class File(val path: String, val text: Outcome<String>) : FolderEvt

    @Serializable @SerialName("git")
    data class Git(val cwd: String, val status: GitState) : FolderEvt

    /** A stage, commit or push ended; a fresh [Git] follows either way. */
    @Serializable @SerialName("gitDone")
    data class GitDone(val cwd: String, val result: Outcome<String>) : FolderEvt

    @Serializable @SerialName("diff")
    data class Diff(val cwd: String, val path: String, val text: Outcome<String>) : FolderEvt

    @Serializable @SerialName("prDefaults")
    data class PrDefaults(val cwd: String, val result: Outcome<com.hyprspace.android.net.PrDefaults>) : FolderEvt

    @Serializable @SerialName("prDetail")
    data class PrDetail(val cwd: String, val number: Long, val detail: com.hyprspace.android.net.PrDetail) : FolderEvt

    /** A pull request was made or changed: a line to show, or why it wasn't. */
    @Serializable @SerialName("prDone")
    data class PrDone(val cwd: String, val result: Outcome<String>) : FolderEvt
}

/** The desktop's `Result`, as serde writes it: `{"Ok": value}` or `{"Err": why}`. */
@Serializable
data class Outcome<T>(@SerialName("Ok") val ok: T? = null, @SerialName("Err") val err: String? = null)

@Serializable
data class DirEntry(val name: String, val dir: Boolean)

@Serializable
data class GitState(val root: String? = null, val branch: BranchInfo = BranchInfo(), val changes: List<GitChange> = emptyList())

@Serializable
data class BranchInfo(
    val branch: String = "",
    val ahead: Int = 0,
    val behind: Int = 0,
    val upstream: Boolean = false,
    val isRepo: Boolean = false,
)

/** [status] is git's two-letter code: staged first, then the working tree (`M `, ` M`, `??`). */
@Serializable
data class GitChange(val path: String, val status: String, val added: Int = 0, val removed: Int = 0) {
    val staged: Boolean get() = status.firstOrNull()?.let { it != ' ' && it != '?' } == true
}

@Serializable
data class BoardUsage(
    val agent: Agent,
    val plan: String? = null,
    val bars: List<BoardBar> = emptyList(),
    val note: String? = null,
)

/** One of an account's limits: how much is used, and when it resets (ms since the epoch). */
@Serializable
data class BoardBar(val label: String, val percent: Double = 0.0, val resetsAt: Long? = null)

@Serializable
data class Board(
    val spaces: List<BoardSpace> = emptyList(),
    val threads: List<BoardThread> = emptyList(),
    val agents: List<AgentInfo> = emptyList(),
    val start: StartPrefs = StartPrefs(),
    val theme: BoardTheme = BoardTheme(),
    /** Someone used the computer's keyboard or mouse in the last two minutes. */
    val present: Boolean = false,
    val usage: List<BoardUsage> = emptyList(),
    val strain: Strain = Strain(),
)

/** What the computer runs short of right now: memory or disk left in bytes, or CPU use in percent. */
@Serializable
data class Strain(val memory: Long? = null, val disk: Long? = null, val cpu: Int? = null) {
    val any: Boolean get() = memory != null || disk != null || cpu != null
}

@Serializable
data class BoardSpace(
    val id: Long = 0,
    val name: String = "",
    val path: String = "",
    /** Fill and lettering, light side then dark. */
    val tag: List<Long> = emptyList(),
)

@Serializable
enum class BoardKind {
    @SerialName("terminal") Terminal,
    @SerialName("structured") Structured,
}

@Serializable
enum class BoardStatus {
    @SerialName("idle") Idle,
    @SerialName("working") Working,
    @SerialName("waiting") Waiting,
    @SerialName("done") Done,
    @SerialName("failed") Failed,
}

@Serializable
enum class Shelf {
    @SerialName("active") Active,
    @SerialName("settled") Settled,
    @SerialName("snoozed") Snoozed,
}

@Serializable
data class BoardThread(
    val id: Long = 0,
    val space: Long = 0,
    val title: String = "",
    val kind: BoardKind = BoardKind.Terminal,
    val agent: Agent? = null,
    val model: String? = null,
    val modelId: String = "",
    val effort: String = "",
    val status: BoardStatus = BoardStatus.Idle,
    val doing: String? = null,
    val since: Long? = null,
    val unseen: Boolean = false,
    val place: String = "",
    val branch: Boolean = false,
    /** The folder it works in, on the computer. */
    val cwd: String = "",
    val touched: Long = 0,
    val shelf: Shelf = Shelf.Active,
    val rank: Long = 0,
    val live: Boolean = false,
    val pinned: Boolean = false,
    val permission: Permission = Permission.Ask,
    /** Messages waiting for the run to end, oldest first. */
    val queue: List<Prompt> = emptyList(),
    /** What the agent left running in the background. */
    val tasks: List<BgTask> = emptyList(),
    /** The thread that delegated this one, which lists it under itself. */
    val parent: Long? = null,
    /** The pull request from its branch. */
    val pr: Pr? = null,
    /** Whether fast mode is on, when its model has one. */
    val fast: Boolean? = null,
    /** The tool approval it waits on, which a plain allow or deny answers. */
    val ask: String? = null,
    /** Its run ended but work it started in the background still runs: since when, unix ms. */
    val waiting: Long? = null,
)

@Serializable
data class Pr(
    val number: Long = 0,
    val title: String = "",
    val branch: String = "",
    val url: String = "",
    val state: PrState = PrState.Open,
    val checks: Checks = Checks.None,
    val review: Review = Review.None,
    val base: String = "",
)

@Serializable
enum class Review {
    @SerialName("none") None,
    @SerialName("required") Required,
    @SerialName("approved") Approved,
    @SerialName("changesRequested") ChangesRequested,
}

@Serializable
enum class PrState {
    @SerialName("open") Open,
    @SerialName("draft") Draft,
    @SerialName("merged") Merged,
    @SerialName("closed") Closed,
}

@Serializable
enum class Checks {
    @SerialName("none") None,
    @SerialName("pending") Pending,
    @SerialName("passing") Passing,
    @SerialName("failing") Failing,
}

@Serializable
enum class TaskKind {
    @SerialName("command") Command,
    @SerialName("monitor") Monitor,
    @SerialName("subagent") Subagent,
    @SerialName("other") Other,
}

/** A background task; [tool] is the call that started it, a subagent's id. */
@Serializable
data class BgTask(val id: String, val kind: TaskKind, val label: String = "", val tool: String? = null)

@Serializable
data class StartPrefs(
    val agent: Agent? = null,
    val permission: Permission = Permission.Ask,
    /** Per agent: [agent, model, effort]. */
    val picks: List<List<String>> = emptyList(),
    val structured: Boolean = false,
) {
    fun pick(agent: Agent): Pair<String, String> {
        val id = wire.encodeToString(Agent.serializer(), agent).trim('"')
        val p = picks.firstOrNull { it.firstOrNull() == id }
        return (p?.getOrNull(1) ?: "") to (p?.getOrNull(2) ?: "")
    }
}

@Serializable
data class AgentInfo(val agent: Agent, val status: ProviderStatus = ProviderStatus(), val catalog: AgentCatalog)

@Serializable
data class ProviderStatus(
    val id: String = "",
    val installed: Boolean = false,
    val version: String? = null,
    val account: String? = null,
    val plan: String? = null,
)

@Serializable
data class AgentCatalog(
    val agent: Agent,
    val models: List<ModelInfo> = emptyList(),
    val efforts: List<String> = emptyList(),
) {
    fun effortsFor(model: String): List<String> {
        val id = model.substringBefore('[')
        val m = models.firstOrNull { it.id == id }
        return if (m != null && m.efforts.isNotEmpty()) m.efforts else efforts
    }

    /** The model a start runs without a pick: the first, as the desktop's engine launches it. */
    fun modelOr(model: String): String = model.ifEmpty { models.firstOrNull { it.id.isNotEmpty() }?.id.orEmpty() }

    /** The effort a start on [model] runs without a pick, by the desktop's same rule. */
    fun effortOr(model: String, effort: String): String {
        if (effort.isNotEmpty()) return effort
        val levels = effortsFor(model)
        val own = models.firstOrNull { it.id == model.substringBefore('[') }?.defaultEffort
        val usual = if (agent == Agent.Claude) "high" else "medium"
        return own?.takeIf { it in levels } ?: usual.takeIf { it in levels } ?: levels.firstOrNull().orEmpty()
    }

    fun label(model: String): String {
        val id = modelOr(model)
        return models.firstOrNull { it.id == id.substringBefore('[') }?.label ?: id
    }
}

@Serializable
data class ModelInfo(
    val id: String = "",
    val label: String = "",
    val note: String? = null,
    val efforts: List<String> = emptyList(),
    val defaultEffort: String? = null,
)

@Serializable
data class BoardTheme(
    val scheme: Scheme = Scheme.System,
    val light: Palette = Palette(),
    val dark: Palette = Palette(),
)

/** A theme's colors as 0xRRGGBBAA. */
@Serializable
data class Palette(
    val bg: Long = 0,
    val surface1: Long = 0,
    val surface2: Long = 0,
    val surface3: Long = 0,
    val accent: Long = 0,
    val onAccent: Long = 0,
    val link: Long = 0,
    val text1: Long = 0,
    val text2: Long = 0,
    val text3: Long = 0,
    val border0: Long = 0,
    val border1: Long = 0,
    val border2: Long = 0,
    val ink: Long = 0,
    val busy: Long = 0,
    val waiting: Long = 0,
    val ok: Long = 0,
    val error: Long = 0,
    val diffAdd: Long = 0,
    val diffDel: Long = 0,
    val termBg: Long = 0,
    val termFg: Long = 0,
    val cursor: Long = 0,
    val ansi: List<Long> = emptyList(),
    /** Code colors: keyword, string, number, comment, function, type, constant, punctuation. */
    val syntax: List<Long> = emptyList(),
)

@Serializable
data class TermFrame(
    val thread: Long = 0,
    val cols: Int = 0,
    val rows: Int = 0,
    val reset: Boolean = false,
    val drop: Int = 0,
    val len: Int = 0,
    /** Each [index, spans]. */
    val lines: List<JsonArray> = emptyList(),
    /** [line, column] when the cursor shows. */
    val cursor: List<Int>? = null,
    val fit: Boolean = false,
    val paste: Boolean = false,
) {
    fun changed(): List<Pair<Int, List<Span>>> = lines.map { a ->
        a[0].jsonPrimitive.int to wire.decodeFromJsonElement(ListSpans, a[1])
    }

    private companion object {
        val ListSpans = kotlinx.serialization.builtins.ListSerializer(Span.serializer())
    }
}

@Serializable
data class Span(val t: String = "", val fg: Long? = null, val bg: Long? = null, val s: Int = 0) {
    companion object {
        const val RGB = 1L shl 24
        const val BOLD = 1
        const val ITALIC = 2
        const val UNDERLINE = 4
        const val INVERSE = 8
        const val DIM = 16
        const val STRIKE = 32
        const val HIDDEN = 64
    }
}

// ---- a structured thread's journal ----

@Serializable
sealed interface Entry {
    @Serializable @SerialName("prompt")
    data class PromptEntry(val prompt: Prompt) : Entry

    /** [answers] holds a question's picks as (question, answer) pairs. */
    @Serializable @SerialName("answer")
    data class AnswerEntry(val request: String, val answer: Answer, val answers: List<List<String>> = emptyList()) : Entry

    @Serializable @SerialName("run")
    data class Run(val event: RunEvent) : Entry
}

@Serializable
data class Prompt(val text: String = "", val images: List<String> = emptyList())

@Serializable
sealed interface RunEvent {
    @Serializable @SerialName("started")
    data class Started(val agent: Agent, val model: String, val thread: String, val cwd: String) : RunEvent

    @Serializable @SerialName("text")
    data class Text(val text: String) : RunEvent

    @Serializable @SerialName("thinking")
    data class Thinking(val text: String) : RunEvent

    @Serializable @SerialName("tool")
    data class ToolCall(val id: String, val tool: Tool) : RunEvent

    @Serializable @SerialName("toolDone")
    data class ToolDone(val id: String, val ok: Boolean, val output: String) : RunEvent

    @Serializable @SerialName("subagentTool")
    data class SubagentTool(val parent: String, val id: String, val tool: Tool) : RunEvent

    @Serializable @SerialName("subagentToolDone")
    data class SubagentToolDone(val parent: String, val id: String, val ok: Boolean, val output: String) : RunEvent

    @Serializable @SerialName("subagentText")
    data class SubagentText(val parent: String, val text: String) : RunEvent

    @Serializable @SerialName("woke")
    data object Woke : RunEvent

    @Serializable @SerialName("approval")
    data class Approval(val request: String, val tool: Tool, val reason: String? = null, val always: Boolean) : RunEvent

    @Serializable @SerialName("steered")
    data object Steered : RunEvent

    @Serializable @SerialName("usage")
    data class Usage(val input: Long, val output: Long) : RunEvent

    @Serializable @SerialName("context")
    data class Context(val used: Long, val window: Long) : RunEvent

    @Serializable @SerialName("error")
    data class Error(val message: String) : RunEvent

    @Serializable @SerialName("finished")
    data class Finished(val status: RunStatus, val ms: Long, val text: String = "", val error: String? = null) : RunEvent

    @Serializable @SerialName("limited")
    data class Limited(val resets: Long? = null) : RunEvent

    @Serializable @SerialName("failed")
    data class Failed(val message: String) : RunEvent
}

@Serializable
@JsonClassDiscriminator("kind")
sealed interface Tool {
    @Serializable @SerialName("command")
    data class Command(val command: String) : Tool

    @Serializable @SerialName("read")
    data class Read(val path: String) : Tool

    @Serializable @SerialName("edit")
    data class Edit(val changes: List<FileChange>) : Tool

    @Serializable @SerialName("search")
    data class Search(val pattern: String, val path: String? = null) : Tool

    @Serializable @SerialName("web")
    data class Web(val target: String) : Tool

    @Serializable @SerialName("mcp")
    data class Mcp(val server: String, val tool: String, val input: String) : Tool

    @Serializable @SerialName("agent")
    data class AgentCall(
        val description: String,
        @SerialName("agent_type") val agentType: String,
        val prompt: String,
    ) : Tool

    @Serializable @SerialName("other")
    data class Other(val name: String, val input: String) : Tool
}

@Serializable
data class FileChange(val path: String, val kind: ChangeKind, val diff: String)

/** A slash command to offer as `/` is typed: the desktop's own when [agent] is null, else that agent's. */
@Serializable
data class Slash(val name: String, val detail: String = "", val agent: Agent? = null)
