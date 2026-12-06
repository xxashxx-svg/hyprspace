# The phone

A paired Android phone reaches the desktop app directly, with no server between them. Code:
`crates/proto/src/phone.rs` (the messages), `crates/engine/src/phone/` (the bridge),
`crates/ui/src/phone/` and `ui/src/settings/phone.rs` (the board, the asks, Settings), and
`mobile/` (the app).

## The bridge

- **Off until switched on.** `AppState.phone` holds the switch and the network choice; on
  launch the UI sends `PhoneCommand::Enable` from it. Everywhere binds `0.0.0.0`; Tailscale only
  binds each Tailscale address (100.64.0.0/10) and nothing else. Anywhere is Everywhere plus an
  iroh endpoint (docs/internals/machines.md). The app reaches it through `mobile/far`, a Rust
  library that opens a port on the phone and forwards each connection over iroh, so the app's
  TLS, pinning and pairing run unchanged on top. The library is built with the same
  `hyprspace-far` crate the desktop dials with.
- **TLS with a pinned certificate.** The engine makes an ECDSA certificate on first use
  (`rcgen`, kept in `phone.json` beside the state). No authority vouches for it, so the phone
  pins its SHA-256 at pairing and refuses any other. rustls uses aws-lc-rs because reqwest
  already builds it.
- **A WebSocket over it**, one JSON message per text frame (`Up` from the phone, `Down` to it).
  A connection has ten seconds to say hello or pair, and drops after a minute without a word;
  the phone pings every twenty seconds.
- **The port** is 47821, or one the OS picks when that is taken. It is saved, so a phone that
  paired once finds it again.
- **Found again after a move.** A restart can leave the computer on another address (the router
  handed out a new one) or the bridge on another port (an installed copy and a dev copy both
  want 47821). The bridge announces itself over mDNS (`_hyprspace._tcp`, with the certificate's
  fingerprint), and a phone that can't reach any saved address looks for that fingerprint,
  saves where it is now and connects, with no new pairing. A phone connected through Anywhere
  looks too, each time its try at the saved addresses fails: the relays answering would
  otherwise hide a stale address for good. Tailscale addresses don't move, and
  Tailscale only has no announcement.
- `HYPRSPACE_PHONE_BIND` pins one address, for tests and a test copy on loopback, where Windows
  doesn't ask about the firewall.

## Pairing

- Settings, Phone shows a QR code holding `hyprspace://pair?n=&h=&p=&f=&c=`: the computer's
  name, its addresses (LAN first, then Tailscale, virtual adapters left out), the port, the
  certificate's fingerprint and a 24-character secret. A 12-character code from an alphabet with
  no look-alikes (about 60 bits) works the same, for typing.
- The code never crosses the network. The phone sends `proof`, HMAC-SHA256 keyed with the code
  over the fingerprint of the certificate it actually got; the computer checks it against its own
  fingerprint, so a relay through someone else's certificate fails. The computer answers with
  its own proof over `"desktop " + fingerprint`, so a typed pairing, which has no fingerprint to
  pin yet, can't be answered by an impostor either. Cracking a proof offline means guessing 60
  bits inside the five minutes a code lives.
- A code works once and stops after five wrong tries. While the pairing screen is open a new one
  replaces it every five minutes. Ten failed hellos or pairings in a minute shut the door for
  that minute, and at most 16 connections can be waiting to say hello at once.
- A paired phone gets a 32-byte token; `phone.json` keeps only its hash, and the phone seals its
  copy with a key in the Android keystore. Revoke on the computer or Forget on the phone ends it
  on both: the computer sends `Denied { forget: true }` (now, or at the phone's next hello) and
  the phone drops the computer; the phone sends `Leave` and the computer drops the phone. A
  computer that's off when the phone forgets it keeps the phone listed until it's revoked there.
- `PROTOCOL` moves when a message changes shape. A phone on another protocol is told which side
  to update, not let in.

## What the phone sees

- **The board** is the sidebar as data, built by the UI (`Root::board`), because only the UI
  knows which session is which thread and what each row says. It goes out when a phone is
  connected and it changed, checked every 400 ms. Titles and the doing line are cut to one short
  line: some thread titles hold a whole pasted prompt, and one board was 350 KB before that.
- **A structured thread** streams its journal: the engine hands a watcher the journal under the
  journal's own lock, then every entry as it is recorded, streamed text piece by piece, so the
  phone misses nothing and hears nothing twice. Reading a transcript starts no session.
- **Only the end of a long thread.** A journal reaches tens of megabytes, almost all of it tool
  calls, and one message that size blocks the socket for seconds. The phone's `Watch` asks for a
  `tail` in bytes and gets the last whole prompts that fit, and at least the last, with `before`
  counting the prompts left out. "Show earlier" watches again with four times the tail. Item keys
  and the match for a message still on its way count prompts, not entries, because the file joins
  a reply's streamed pieces into one line, so entry counts differ between live and reloaded.
  The browser and other computers send no tail and get the whole journal.
- **A terminal thread** streams its screen. The desktop's emulator lives in the UI, which the
  engine can't reach, so the engine keeps its own (`mirror.rs`) for each terminal a phone watches,
  started from the last 512 KB the session printed. Watching a terminal whose session isn't
  running asks the UI to start it.

## Terminal frames

The phone keeps every line, scrollback included (2000 lines). A frame says: drop `drop` lines off
the top, cut or pad to `len`, then put each changed line at its index. Lines are numbered from the
oldest kept, so a line keeps its number as output scrolls it into history and only new or changed
lines go out. Once history is full and lines fall off, the mirror finds how far by matching the
old line hashes against the new, checked at several places so a run of blank lines can't fool it.
Any shift that lines up gives the phone the right lines; a good one only saves resending them.
Frames go out at most every 50 ms. A line is runs of `Span` with palette indexes or RGB, so the
phone draws them in the desktop theme's own ANSI colors.

## Sizing a terminal for the phone

Reading a 180-column terminal on a phone means tiny text or sideways scrolling, so the phone asks
for the PTY at its own width (`Up::Fit`). Only the width: the rows stay the desktop's, and the
phone scrolls through them. ConPTY repaints its whole screen when the height changes and
overwrites the lines the emulator just pulled down from scrollback, so a phone that resized the
height each time its keyboard opened, or each time it came back to a thread, lost 20 lines a go.
A width change still repaints, and can leave a line or two wrong at the edge of the screen.

The engine keeps the width the desktop last asked for, and sets the PTY back to it when the
phone leaves the thread, 20 seconds later so a phone hopping between threads doesn't resize back
and forth, or at once when the phone disconnects. The desktop shows a strip while the phone has
the width; typing there sends `PhoneCommand::Take` and gives it back. The phone asks again only
when its own width changes or its user presses Fit to phone, never on its own after the desktop
took it back.

## What the phone does

Everything that changes a thread goes through the UI as a `PhoneEvent::Ask`, done by the same
code as the click: a message to a structured thread goes through the transcript view, so the
desktop shows it too; a new thread starts without taking the desktop's screen; bringing back a
snoozed thread wakes it.

A message from the phone runs a slash command the way the box does, and the notes it adds come
back as `Down::Note`. The phone does a few itself, where the result shows on it: `/copy` and
`/export` fill its clipboard, an empty `/model` or `/effort` opens its model sheet, and `/clear`
opens a new thread. The desktop answers the rest, and one that only shows on the computer (`/diff`,
`/skills`) says so. The commands the phone offers as `/` is typed come in `Down::Commands`, sent
on connecting and only when they change, since a board goes out on every status change. The phone
shows no pending bubble for a `/` message, since it may never become one. `/btw` isn't offered:
a side chat lives in the desktop's dock, and the board leaves side chats out.

A message sent while a structured thread works joins the desktop's queue, the same queue the
desktop's box fills. The board carries each thread's queue and background tasks, and the phone
acts on them with `Steer`, `Unqueue` and `StopTask`. A queued message is named by its place and
its words, since the queue can move between a board and the tap. The phone shows this, and the
permission picker in its model sheet, only for a desktop new enough to answer (`Link.desktopAtLeast`, which keeps
the last version it saw while reconnecting); an older one gets the box as it was. The browser
page shows the same queue and tasks.

A thread's folder is the board's `cwd`. The phone reads it and works its git with the same
`FolderCommand`s another computer sends, less the ones that change files, add or remove
worktrees, or open apps (`Bridge::folder`), so a phone commits, pushes, and opens or merges the
branch's pull request, but never writes a file.
A phone's requests stay inside the board's thread and space folders, checked after following
links and `..`; another computer's don't. Images and videos a reply points at come over `Fetch`,
which answers with a `/media/<token>` link on the bridge's own port. The phone downloads it over
the pinned connection, so files of any size stay off the WebSocket. A token is random, names one
file, and lasts an hour. A fork from a reply sends the count of prompts to keep and the last
one's words; the desktop forks there when the words match, and finds the prompt by its words
when they don't.

A run the app's closing cut off has no end in the journal. The phone and the page close it when
the next CLI process starts: always on a whole journal, and live only when a steer came first,
since a process can also restart in the middle of a run.

OkHttp's `send` returns true once a frame is queued, so a message can vanish into a socket that
died without closing. The link pings when a tick (5 seconds on screen, 30 behind) passes with
nothing heard, and drops the socket after two unanswered pings, or three seconds after a network
change with no answer. It counts ticks rather than reading the clock, because Android's
`delay` stops in deep sleep and the clock doesn't: a phone waking up pings before it gives up.
After a reconnect, once the new line has brought the whole transcript, the phone resends a
message the computer's transcript and queue don't show. A queued message still unconfirmed after 30 seconds goes back into the box.
The Android emulator's NAT (`10.0.2.2`) freezes a fresh socket in both directions a few
seconds in, so test link behavior over `adb reverse` and `127.0.0.1` instead. Keystrokes for a terminal go straight to the PTY; a paste with line
breaks goes in bracketed when the program asked for that.

## The app

Kotlin and Compose, no JavaScript layer, so scrolling a long transcript or a terminal stays
smooth and the APK is 8.5 MB. It follows the desktop's theme (both sides come with the board) and
fonts (Geist, and the terminal's Nerd Font build).

- `Link` races every address the computer gave, a quarter second apart, and keeps the first that
  answers. It reconnects on its own, sooner when the network comes back or the app comes to the
  front.
- Notifications are off until switched on in the app's Settings. On, a foreground service keeps
  the line open in the background, which is the only way Android lets an app hear from a
  computer without a push server. They come from the board's changes: a thread that starts
  waiting, and if asked, one that finishes or fails. Never while the app is open, and never while
  someone is at the computer: the engine reads how long since the keyboard or mouse was used
  (`GetLastInputInfo`, `CGEventSourceSecondsSinceLastEventType`) and sets the board's `present`
  within two minutes of it. When `present` turns off, whatever is still waiting notifies then,
  since it asked while the user was at the computer. The service starts again after a reboot.
- Typing in a terminal goes straight in, with no text box (`KeyInput`): a view that poses to the
  keyboard as an editor holding nothing, so whatever the keyboard commits, deletes or presses
  becomes terminal bytes, and a Ctrl key leaves no stray letters. The screen follows its bottom
  line unless the reader scrolled up, so the prompt stays in view when the keyboard opens.
- Haptics go through `View.performHapticFeedback` (`ui/Feel.kt`), so the phone's own touch
  feedback setting turns them off and the app has no switch of its own. Android's newer effects
  play nothing on older phones, so each kind names a fallback that exists from Android 10. The
  thread on screen gets no notification, so it buzzes instead: ticks while a reply streams, a
  firmer one when it waits on you, and one when the run ends.
- Allow and Deny sit on the notification itself when the thread waits on a plain tool approval,
  which the board names in the thread's `ask`. Questions and plans need the thread open, so they
  get no buttons. Allow asks for the phone's unlock (`setAuthenticationRequired`), and before
  Android 12, where nothing enforces that, only Deny is offered. The answer goes over the line
  the service already holds; if it can't, the notification comes back saying so.
- What's read is the phone's own (`data/Notes.kt`). The board's `unseen` only clears when the
  thread is opened on the computer, so the phone keeps the `touched` each thread had when it last
  showed it, and a row is unread while `unseen` is set and that differs. Drafts live in the same
  file, per computer and thread, since every computer numbers its threads from the start.
- Code is colored on the phone by `model/Highlight.kt`, which reads characters rather than
  grammar: tree-sitter's grammars are native code the app would carry for every language, and a
  block that is still streaming in has to color without failing. The colors are the theme's own,
  in the palette's `syntax`; a desktop from before it sent them gets the terminal's ANSI colors.
- A model pick sends fast mode along (`Ask::Model.fast`, from the board's `fast`), because the
  computer reads a pick without it as fast mode switched off.
- A thread the phone starts opens from `Down::Started`, which names it. Guessing it from the
  board's new ids, as a fork still does, opens the wrong thread when two appear together.
- The usage widget draws what the app last saved from the board. A widget can't hold a
  connection, so it shows when its numbers are from.
- What another app shares (text, photos, files) waits in `Nav.shared` until the user picks a
  thread or starts one; it becomes that thread's draft and attachments, or a paste in a terminal.
- The QR reader is ML Kit from Google Play services, which fetches its model once; bundling it
  would add 20 MB of native code.
- The wire fixtures in `app/src/test/resources/wire` are written by the proto test
  `the_phone_reads_and_writes_these_exact_lines`. The app's tests read every desktop message and
  write the phone's own byte for byte, so the two sides can't drift apart unnoticed.

## Browsers

Settings, Phone, Browser lets a browser open HyprSpace. It speaks the phone's protocol, so the
board, transcripts, terminal frames and asks need nothing new.

- **On the local network, from the bridge.** The bridge's own TLS port serves the page
  (`engine/web/`, built into the binary) next to the WebSocket, which it tells apart by the
  upgrade header. No authority vouches for that certificate, so the browser warns once.
- **On the tailnet, through Tailscale.** When this computer is signed in to Tailscale, the engine
  also listens on a loopback port and runs `tailscale serve --bg --https=47823` against it, so
  the browser gets a real certificate on the machine's `ts.net` name and no warning. Turning the
  switch off runs `tailscale serve --https=47823 off`. A tailnet without HTTPS certificates gets
  the admin link Tailscale printed. `HYPRSPACE_PHONE_BIND` leaves Tailscale alone, for tests.
- **Pairing by code.** JavaScript can't see a certificate, so a browser's proof is HMAC-SHA256 with
  the typed code over the word `browser`. The code still never crosses the wire, but unlike the
  phone's proof it isn't bound to the certificate: someone who got a browser past the warning
  with their own certificate during pairing could relay it. The token sits in the page's
  `localStorage` and shows in the device list as a browser, revoked like a phone.
- **No build step.** The page is plain ES modules with no dependencies, so a change to it is a
  rebuild of the engine and nothing else. `transcript.js` folds journal entries the way
  `model/Transcript.kt` does.
- It only works while HyprSpace runs, like the phone.
