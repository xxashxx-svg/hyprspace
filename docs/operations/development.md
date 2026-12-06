# Development

## Setup

- **Rust 1.98.1** through [rustup](https://rustup.rs) (`rustup toolchain install 1.98.1`), the
  toolchain CI uses.
- **Windows:** the MSVC C++ build tools ("Desktop development with C++" in the Visual Studio Build
  Tools). [NSIS 3](https://nsis.sourceforge.io) only to build the installer.
- **macOS (Apple silicon):** Xcode, its command-line tools (`xcode-select --install`) and the Metal
  toolchain GPUI compiles its shaders with (`xcodebuild -downloadComponent MetalToolchain`).

The first build compiles GPUI and takes a few minutes, about 15 on a Mac.

## Running it

```bash
./scripts/dev.ps1                     # rebuild on every save, swap the running app
./scripts/dev.ps1 -Fresh              # start the dev copy's state over
cargo run -p hyprspace -- <folder>    # one run, opened on a folder
```

`scripts/dev.ps1` keeps its own state in `~/.hyprspace/dev`, copied once from your real threads
with none of them open, so it never writes over the installed app's state or launches its agents.
The dev loop is Ash's, and Ash chats in the copy it runs. An agent checking its own change uses
[a test copy of its own](#a-test-copy-of-your-own).
The app on screen keeps running until a build succeeds. Windows dev builds link with `rust-lld`
(`.cargo/config.toml`) and dependencies carry no debug info, which took a one-file change from
about 14 s to 7 s.

A plain `cargo run` shares `~/.hyprspace/native` with an installed copy. Set `HYPRSPACE_STATE_DIR`
to another folder to keep them apart.

Checks that should have no side effects:

- `HYPRSPACE_USAGE_FIXTURES` reads usage from files instead of the endpoints.
- `HYPRSPACE_OPEN_LOG` logs editor and Explorer launches instead of running them.
- `HYPRSPACE_DEBUG_HOOKS=1` logs Claude's hook payloads (they hold prompts).

## A test copy of your own

A copy of the app on state you wrote, running the real `claude` and `codex`, for seeing a change
without touching anyone's threads. On Windows, in PowerShell from the repo root. A shell that
keeps no variables between calls runs steps 1 to 3 as one script and reads the PID back from
`$dir\pid.txt` later.

Several threads test at once, so each uses a folder of its own: one shared folder means another
thread's build overwrites your exe and its stop closes your copy.

1. Build the app and copy it out of `target/` into your folder. A running exe is locked, and the
   next build writes there.

   ```powershell
   $dir = "$env:TEMP\hyprspace-test-$($env:CLAUDE_CODE_SESSION_ID.Substring(0, 8))"
   cargo build -p hyprspace
   New-Item -ItemType Directory -Force "$dir\state\journals" | Out-Null
   Copy-Item target\debug\hyprspace.exe $dir
   ```

2. Write `$dir\state\state.json`. Every field has a default except a launch's `agent`, `cwd` and
   `permission`. Leave out `resume`, so no thread can reopen a real conversation:

   ```json
   {"spaces":[{"id":1,"name":"test","cwd":"C:\\path\\to\\folder","threads":[
     {"id":2,"title":"Test","kind":{"type":"structured","launch":
       {"agent":"claude","cwd":"C:\\path\\to\\folder","permission":"ask"}}}]}],
    "nextId":3,"active":2,"introSeen":true,"composer":{"agent":"claude"}}
   ```

   Spaces and threads share one id counter, and `active` is the thread that opens.
   `$dir\state\journals\thread-2.jsonl` holds what the thread replays, one `Entry`
   (`crates/proto/src/state.rs`) per line. Write as much as the test needs: a scrolling bug wants
   250 prompts, not 3.

   ```json
   {"type":"prompt","prompt":{"text":"Hello","images":[]}}
   {"type":"run","event":{"type":"text","text":"A reply."}}
   {"type":"run","event":{"type":"finished","status":"done","ms":0,"text":"","error":null}}
   ```

3. Start it on that state, with usage and opens kept local:

   ```powershell
   $env:HYPRSPACE_STATE_DIR = "$dir\state"; $env:HYPRSPACE_OPEN_LOG = "$dir\open.log"
   $env:HYPRSPACE_USAGE_FIXTURES = "$dir\usage"
   $app = Start-Process "$dir\hyprspace.exe" -PassThru
   $app.Id | Out-File "$dir\pid.txt" -Encoding ascii
   ```

   Every prompt it sends runs on Ash's subscription: one line ("Reply with the word ok") on the
   cheapest model the composer offers. Send the next input only once a capture shows the reply,
   never on a timer. Don't press an agent's Update in it; that updates Ash's real CLIs.

4. Drive it by `$app.Id`. Find its window, post `WM_MOUSEMOVE`, `WM_LBUTTONDOWN`, `WM_LBUTTONUP`,
   `WM_CHAR` and `WM_KEYDOWN` to it in client pixels, and capture it with `PrintWindow` (flag 3)
   after `SetProcessDPIAware`. A chord with Ctrl or Alt needs the modifier held through
   `AttachThreadInput` and `SetKeyboardState`. Posted clicks don't reach the sidebar, so pick the
   thread that opens with `active` instead.

5. Close it with `$app.CloseMainWindow()` and wait for it to exit, so it ends its terminals.
   Check first that `pid.txt`'s PID is still your folder's `hyprspace.exe`. A
   thread still working makes it ask first, and a second `CloseMainWindow()` is the yes. Force it
   by that PID only if it hangs, then check for a leftover `OpenConsole.exe` whose parent was that
   PID.

## The check

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

CI runs it on Windows and macOS (`.github/workflows/check.yml`).

## Measuring

`crates/bench` times the hot paths on input it generates from a fixed seed, so two runs measure
the same work: journals, saved state, opening and streaming a transcript, markdown, highlighting,
the terminal emulator, the phone's board, git status, and a whole run through the fake CLI.

```bash
cargo build --release -p hyprspace-harness --bin fake-cli   # only the harness case needs it
cargo run --release -p hyprspace-bench                      # every case, one table
cargo run --release -p hyprspace-bench -- markdown          # the cases whose name has "markdown"
```

Before work meant to make something faster, write the numbers down, then compare after:

```bash
cargo run --release -p hyprspace-bench -- --json before.json
cargo run --release -p hyprspace-bench -- --compare before.json
```

`--fail-over 25` exits 1 when a case's median is more than 25 percent slower than the file's.
Keep results files outside the repo. Compare only runs from the same machine, and close what
you can first: a build running beside it moves every number. The check doesn't run it, because
timings on shared CI machines don't mean much.

A new hot path gets a case in `crates/bench/src/cases.rs`. What it times in `crates/ui` comes
through `hyprspace_ui::bench`, the one door into that crate's private modules.

It can't see a frame. For drawing, run `scripts/dev.ps1`'s build and pick "Show or hide frame
times" in the palette.

## Building packages

```bash
cargo build --release -p hyprspace    # target/release/hyprspace(.exe)
./scripts/package-windows.ps1         # target/package/HyprSpace_<version>_x64-setup.exe
bash scripts/package-macos.sh         # target/package: HyprSpace.app, its .app.tar.gz, a dmg
```

A Mac build without the Apple secrets is not notarized, so its first launch is blocked: right-click
the app, Open, then Open (once), or System Settings, Privacy & Security, Open Anyway. A local build
without `MACOS_SIGNING_CERTIFICATE` is signed ad hoc, so macOS treats each one as a new app and asks
for permissions again. A locally built app never updates itself.

## The Android app

`mobile/` is a Gradle project: Kotlin, Compose, AGP 9. It needs JDK 17 and the Android SDK
(`ANDROID_HOME`, or `sdk.dir` in `mobile/local.properties`) with platform 37. Every build also
builds `mobile/far`, the Rust library behind Anywhere, so it needs Rust with the
`aarch64-linux-android` and `x86_64-linux-android` targets and `cargo install cargo-ndk`. Gradle
installs the NDK it names on its own.

```bash
cd mobile
./gradlew assembleDebug          # app/build/outputs/apk/debug, installs as "com.hyprspace.android.dev"
./gradlew testDebugUnitTest      # the wire fixtures, the transcript, terminal frames, pairing links
./gradlew assembleRelease        # shrunk; signed with the debug key unless the release variables are set
```

To try it against a dev build, set `HYPRSPACE_PHONE_BIND=127.0.0.1` for the desktop: the bridge
stays on loopback, so no firewall asks about it, and an emulator reaches it at `10.0.2.2`. Pair
by opening the QR code's link with the host swapped, `adb shell am start -d
"hyprspace://pair?...&h=10.0.2.2&..."`, or type `10.0.2.2:47821` and the code by hand.

A change to `crates/proto/src/phone.rs` or the types it carries rewrites the fixtures the app's
tests read: `HYPRSPACE_WRITE_FIXTURES=1 cargo test -p hyprspace-proto phone`.
