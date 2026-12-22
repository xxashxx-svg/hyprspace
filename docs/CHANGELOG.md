# Changelog

Release notes for HyprSpace. Written **at ship time** — when you ask to ship, the agent looks at what
changed since the last release and writes a few user-facing bullets; `deploy.ps1` records them here
and uses them as the release notes + the in-app "What's new" notification. No per-task bookkeeping.

## 0.24.60 — 2026-12-22

- Redesigned the secret entry card. You can now reveal or hide your secret using the eye icon. Secrets automatically hide when you switch away.

## 0.24.59 — 2026-12-21

- Claude and Codex can now request secrets through a private, masked input field. Temporary secret files are automatically deleted when the run ends.

## 0.24.58 — 2026-12-16

- Long threads open without freezing the app. The largest thread we tested went from a 0.66 second freeze to under 0.1 seconds.

## 0.24.57 — 2026-12-06

- Open, review and merge pull requests from the dock
- Issues tab in the dock, and new threads from an issue
- Search in files with Ctrl+Shift+F
- See and add MCP servers in Settings
- Change the app's shortcuts in Settings
- Split the terminal under a thread in two
- Claude's tool calls show while they are written

## 0.24.56 — 2026-12-05

- Reply to a response from a button under it, with a strip over the reply box that stays with the draft
- Runs that were going when HyprSpace updated or quit pick up after the restart
- The sidebar shows Waiting while a finished run's background work still runs
- Draw on images in a draft: pen, arrow, text and eraser, with undo

## 0.24.55 — 2026-12-02

- Tabbed right dock with a home page: open Files, Changes, Automations or a side chat as tabs and close them from the tab
- Markdown files open rendered, with a switch to their source
- Right-click a text box for Cut, Copy, Paste and Select All, and Ctrl+Z / Ctrl+Shift+Z undo and redo a word at a time
- The model menu has a real search box with a cursor
- GPT-6.2 models, and each Claude model starts on the effort T3 Code recommends
- File menus add Copy relative path
- A warning in the sidebar when the computer runs low on memory, disk or CPU

## 0.24.54 — 2026-11-26

- Sharper text everywhere, with thinner icons to match
- A tidier composer, settings and sidebar
- Deeper green and red for diff counts on light themes
- The phone app gets your theme's code colors, fast mode and approvals it can answer from a notification

## 0.24.53 — 2026-11-14

- Fable 5.2 in the model list, with fast mode
- GPT-6.1 Sol, GPT-6 Sol, GPT-6 Luna and GPT-6.1 Terra in the Codex list
- Fable 5.2, Sonnet 5.5 and Haiku 5.5 start at Medium effort, as in Claude Code
- Settings shows whether each phone and computer is on LAN, Tailscale or Anywhere
- The phone app shows each thread's pull request and its checks

## 0.24.52 — 2026-11-11

- Phones can now reach a computer set to Anywhere from any network, with the latest Android app
- A connection through the relays moves back to Wi-Fi or Tailscale as soon as the computer answers there

## 0.24.51 — 2026-11-11

- Your other computers can reach this one from any network, without Tailscale. Set Settings, Phone, Networks to Anywhere and pair with the copied link
- Computers paired before pick up the new route on their next connection
- File paths a reply writes from the folder above a thread's folder now open too

## 0.24.50 — 2026-11-09

- File paths in replies show as the file's icon and name, and open the file on click
- Inline code sits in rounded chips, and tables and code blocks are flatter and easier to read
- The changed-files card is compact, with file icons, and shows up to 8 files before Show more
- The interface font is now Inter. Geist is still in Settings, Appearance
- Hovers fade in, and long messages, folds and the file tree slide open
- The transcript and sidebar have a scrollbar you can drag
- The stop button is red while a run is live, and the prompt box is lighter

## 0.24.49 — 2026-11-06

- New default theme: a raised sidebar over a darker canvas with softer, higher-contrast text. The old look is kept as Onyx
- Thread rows are two lines, and the sidebar list fades at its edges and scrolls without stutter
- Settle, snooze and discard now offer Undo in the sidebar's foot instead of a toast
- Back and forward buttons in the title row, plus Settings and Usage buttons at the foot of the sidebar
- The right panel's tabs are one switch, side chats keep Bring back and Delete in the tab row, and the Files tab is cleaner
- The file viewer is wider, and HTML files open in your browser from it
- The palette, menus, tooltips, the new thread screen and Settings are cleaner and easier to read
- Long conversations keep a short tick rail, and long lists of past sessions fold behind Show more
- /btw side chats keep the thread's model and access

## 0.24.48 — 2026-11-05

- Copying and pasting no longer bring back the old clipboard when another program holds it for a moment

## 0.24.47 — 2026-11-05

- Dragging pictures, videos and files onto a thread's reply box attaches them again
- Working for shines while the agent works, like Thinking does

## 0.24.46 — 2026-11-03

- The working line sits under your message even when the last run's edits land after it
- A reply no longer splits in two, and its steps stay together, when the last run's edits land while it streams
- A run's summary no longer counts the edits of the run before it
- Resuming after the app closed mid-run sends your queued prompt again instead of a plain continue
- A settled thread ends with when it settled and Bring back
- A message typed in a settled or snoozed thread shows as a draft at the top of the sidebar
- The usage card names Claude's plans Max and Ultra, as Anthropic now calls them

## 0.24.45 — 2026-11-03

- Replies no longer flicker as they stream: numbered lists, bold labels, headings, code fences, links and pictures show once they're whole
- The view glides steadily as tables and lists arrive, and keeps your place when a run ends
- Clicking or double-clicking a step no longer selects text or shows Cite
- A small touchpad bump or a sideways swipe over a table no longer stops the view following the reply
- A running command shows its newest output lines
- Long error messages wrap inside their card

## 0.24.44 — 2026-11-03

- The title bar shows the project, the thread that started this one, and the title. Click the title for its menu, double-click to rename
- Replies show as they arrive, and each new paragraph, list or code block fades in
- Working for sits under your message and becomes Worked for when the run ends
- Esc closes menus

## 0.24.43 — 2026-11-01

- Runs show as live steps, with a spinner on the step at work
- The composer floats over the transcript, which fades out behind it
- /btw opens a side chat in a tab of the right sidebar
- Delegated threads get cards in the parent, one-line rows in the sidebar and a bar in the child
- Agents can schedule work into their own thread, listed under Automations in the right sidebar
- The clock beside Send sets up an automation in plain sentences, and Settings can edit them
- Scheduled times use a 12-hour clock
- Closing HyprSpace with work running lists the threads it would stop
- Fixed runs that jumped when opened and the newest rows hiding behind the composer

## 0.24.42 — 2026-11-01

- Update Claude Code and Codex from the app: the update chip lists what's behind and updates each through its own updater
- Every thread names a real model and effort instead of Default. Opus 5.5 starts at Medium
- Ctrl+Enter starts a thread in the background, and steers the run in a thread
- Search Settings, jump straight to a row, and reset what you changed
- Answer approvals with Alt+Y, Alt+A and Alt+N. Ctrl+1-9 opens a thread, Ctrl+Shift+J the next one waiting on you
- View changes shows what the last run changed, beside Uncommitted and Branch
- Scheduled tasks run a message every few hours, daily, weekly, or when CI fails or a pull request opens
- Paste a repository link to clone it, send one message to several models at once, and hand a thread to the other agent
- Pull requests sit on the right of a thread's row, and the ports a thread opened show in its title row
- Cites sit inline in the prompt, the next queued message sends after Stop, and notifications are under Experimental

## 0.24.41 — 2026-10-31

- New threads save as drafts in the sidebar, with the agent, model, effort and access you picked
- Cite adds the selected text as a chip over the reply box, with an optional note
- Settings, Resources shows CPU, memory and disk use for HyprSpace and each thread
- An optional Working section in the sidebar (Settings, General, Experimental) holds threads while their agent works and brings them back when they finish or need you
- The window opens where you left it
- Stop always ends a run within about 10 seconds, even when an agent stops responding
- New worktrees get a short folder name, and the branch takes the thread's title once it has one

## 0.24.40 — 2026-10-30

- Fixed a thread that could hang on Working, then on Stopping, when the first message after the app started had an image
- Stop now always ends a Claude run within a few seconds, even when Claude stops responding
- /btw with a large screenshot no longer hangs

## 0.24.39 — 2026-10-30

- Click the mouse wheel in a thread to autoscroll. Move up or down to set the speed, and click or press Esc to stop
- Start selecting text from beside or between lines, not only on the words
- Shift+click extends a selection, and a drag after a double click selects whole words
- Command input and output in a thread can be selected
- Dragging across a link selects it instead of opening it

## 0.24.38 — 2026-10-30

- /btw with images attached runs as a side question right away instead of waiting in the queue
- Pressing Up to bring back a sent message brings back its images too

## 0.24.37 — 2026-10-28

- Your phone can open a thread's files, see what changed, and commit and push
- Fork a thread from any reply on your phone, and regenerate its title there
- Images and videos in replies show on your phone
- An approval that lands while you type waits until you stop, so Enter can't deny it
- Select terminal output and add it to the chat
- Closing HyprSpace while a thread works asks first
- A thread whose agent is signed out or not installed says so and offers the fix
- Type @ to give the agent another thread's conversation
- Fixed a redirect that could leave a run waiting on a hidden approval

## 0.24.36 — 2026-10-26

- Finished runs fold their work under one Worked for line
- Approvals wait above the box, and a message you send denies them and redirects the agent
- New threads name themselves with a small model, and Regenerate title is in the thread menu (switch in Settings, General)
- /btw side questions and more slash commands, on the phone and in the browser too
- Select text in a reply and Cite it into the box
- Drop files anywhere in the window, and videos get their own markers
- A refreshed composer, menus and turn rail
- Big threads open much faster

## 0.24.35 — 2026-10-25

- Opening a thread that finished while you were away lands at the end instead of scrolling through the reply
- File paths in a reply open in the viewer, at the line they name
- A picture a reply shows on its own line appears in the transcript
- A New line marks where you stopped reading
- The phone queues messages while a thread works and shows its background tasks, questions, plans and task lists
- The browser page shows the queue and background tasks

## 0.24.34 — 2026-10-24

- Pictures a tool returns, like screenshots, show only when you open its row, so they no longer crowd the thread

## 0.24.33 — 2026-10-24

- Long replies stream, glide and scroll smoothly, with far less redrawing
- The line under a reply says what the agent is doing: thinking, writing, running a command or waiting for you
- Resume sends your message again when the app closed before the agent got it
- A message sent after the app closed mid-run no longer shows as a steer
- A background subagent's row shows its latest steps instead of loading forever
- The file viewer has scrollbars

## 0.24.32 — 2026-10-24

- On macOS, HyprSpace is now signed with a lasting certificate, so Accessibility and Screen Recording stay granted across updates
- After this update, grant them one last time in System Settings, Privacy & Security

## 0.24.31 — 2026-10-23

- Type / anywhere in a message to pick a skill. Commands still go at the start
- Plugin and claude.ai skills show up with what they do, even before a thread has run
- Pick a Codex skill, or type its $name, and Codex runs it
- A picked skill shows as a chip you delete with one keypress
- Typing a path like /usr/bin no longer opens the command list, and sm finds show-me
- Add a picture to the top of the sidebar in Settings, Appearance
- Claude's questions no longer leave a spinning row above their card
- No project threads show their own folder name in the title bar

## 0.24.30 — 2026-10-23

- Start a thread with no project from the + button, the composer's folder menu or Ctrl+K. Each one gets a folder of its own
- Projects show their own logo, and a thread's menu lets you pick an emoji, an image or a color for its project
- Answer Claude's questions in your own words with Other, or pick Chat about this to talk it over first
- /login in a structured thread signs you in again in a terminal below
- Claude's Chrome tools work in structured threads when you've turned them on in Claude Code
- Working stays on when Claude keeps going after a background task finishes
- Bold, code, links and tables no longer flash raw markdown while a reply streams
- A thread that finished while you were away shows its reply at once when you open it
- Copy appears on a reply once it has finished

## 0.24.29 — 2026-10-21

- Pasted images get an [Image N] marker you can hover to preview, Ctrl+click to open, and delete as one piece
- Alt+V pastes images in the composer, like in the terminal
- Pictures a tool returns, like screenshots, show in the transcript
- A running Codex command shows its output live
- After an update, threads that were mid-run pick back up on their own and hear which background work stopped
- Folds open and close smoothly, and running tools show a new ring spinner
- Fast clicks on the sidebar and files panel buttons no longer get lost
- On macOS, Settings can ask for screen recording and accessibility so agents can take screenshots
- A calmer exit from the intro

## 0.24.28 — 2026-10-21

- The taskbar shows the new icon right after an update

## 0.24.27 — 2026-10-21

- Web addresses in replies are links you can click

## 0.24.26 — 2026-10-21

- Smoother scrolling with the mouse wheel
- Background tasks link to the tool call that started them
- Long text in one-line boxes slides to follow the cursor
- A picture behind the new thread screen: 28 built-in wallpapers or a folder of your own, with effects, a theme taken from the picture, and glass
- Approvals ask in a smaller card, and Codex commands show without their PowerShell wrapper
- A new logo, and the default theme trades its blue for a neutral accent

## 0.24.25 — 2026-10-20

- Clicking a tick on the prompt rail lands on that prompt, even in threads that have been open a long time.
- A run's "Edited files" card stays above the message you queued after it.
- Tall images in your messages stay inside the message.
- Code blocks without a language have even space above and below.

## 0.24.24 — 2026-10-20

- Commands and subagents Claude leaves running in the background now show above the message box, each with a Stop button.
- Click a background task to see its command and its latest output, refreshed every second.
- A thread's sidebar row says when something is running in the background.
- Tool calls, thinking and subagent cards fold shut with an animation, the same way they open.

## 0.24.23 — 2026-10-19

- The prompt rail on the left fits the window in long threads, and every tick stays reachable.
- In long threads the rail stays hidden until you move near it or scroll fast, and it fades in and out.
- Jumping to a prompt from the rail or with Alt+Up and Alt+Down always scrolls smoothly and lands on that prompt.
- Press Up in an empty message box to edit your last queued message. An edited message goes back to its old place in the queue.

## 0.24.22 — 2026-10-19

- Press Ctrl+F in a structured thread to find text, and Enter to step through matches.
- Fork a thread from any of your messages to try another way, and keep the original.
- Ctrl+K now searches what was said in your structured threads.
- A run that took a while ends with how long it worked.
- A failed run has a Try again button.
- Alt+Up and Alt+Down jump between your messages.
- Drag queued messages to change their order. Images in an unsent message stay after a restart.
- Type ultrathink in a Claude thread and the reply box gets a rainbow ring.
- The folder picker can make a new folder.
- Clicking the terminal's find bar no longer sends your typing back to the terminal.

## 0.24.21 — 2026-10-18

- Queued messages have an Edit button that puts the message back in the reply box.
- Picking an answer to Claude's question no longer jumps ahead. Click Next when you're ready.
- The x on an attached image is bigger, and clicking it no longer opens the image.

## 0.24.20 — 2026-10-18

- Open HyprSpace in a browser on your network, or on your tailnet with Tailscale. Turn it on in Settings, Phone, and pair with the code.
- Switch a Claude or Codex thread between terminal and structured from its right-click menu.
- Zoom in and out with Ctrl and plus or minus, like a browser. Ctrl+0 resets it.
- A run cut off when the app closed now has a Resume button, and a message you were typing in a structured thread is still there after a restart.
- The usage meter shows how much is used and when it resets.
- Replies fade in as they stream, the Settings sidebar can be resized, and the undo toast is cleaner.

## 0.24.19 — 2026-10-15

- Press Ctrl+` in a structured thread for a terminal under the chat, with tabs for more shells.
- Type /model, /effort, /plan, /clear or /context in a structured thread. Commands that need their own screen say to use a terminal thread.
- Point at one of your messages and click the pencil to edit it and carry on from there.
- Codex threads show their plan as a task list and ask their questions in a card.
- Change the model, effort or access while a thread works. The change applies when the run ends.
- Replies to commands like /usage keep their line breaks.
- Swipe the update and What's new cards to the side to dismiss them.

## 0.24.18 — 2026-10-15

- Checking your projects' git status starts about a quarter as many git processes, so the app uses less CPU.
- The files and git panel, and the window around it, only redraw when something in them changes.

## 0.24.17 — 2026-10-14

- Play MP4, MOV and M4V videos inside the app, with sound, seeking, volume, zoom and drag.
- Click an image or a video in a sent message to open it.
- Start a thread in its own git worktree from the composer and pick the branch it starts from. When it's done, merge it, open a pull request or remove it from the thread's menu.
- A structured run now ends with a card listing the files it edited, with a button to undo them.
- Compacting shows in the sidebar and has its own spinner.
- Tables in replies size their columns to fit their content, and wide tables scroll sideways.
- An update button sits next to Settings, and clicking the logo opens a new thread.
- The question card is redesigned, and hovering a settled thread shows when it started and last ran.

## 0.24.16 — 2026-10-11

- Updates install quietly in the background and reopen the app, with no installer window
- A failed update reopens the app and offers to try again
- Updating asks first when threads are still running
- A long message scrolls inside the message box instead of pushing the thread off screen
- Click an attached image to see it full size
- Fast mode for Opus 5.5, Opus 5 and Opus 4.8, paid from usage credits
- Older Claude models are back, folded under Legacy models
- /compact shows Compacting while it runs and how much it saved
- A paired computer that goes to sleep shows as offline, and a message to it says it didn't arrive

## 0.24.15 — 2026-10-10

- Run threads on your other computers. Pair one in Settings, Computers, see its threads in your sidebar, and pick which computer a new thread starts on.
- Pasting into a terminal no longer stalls, and the app stays smooth while agents work.
- Structured threads are on by default in Settings.
- Sonnet 5.5 and Haiku 5.5 are in the model list.
- The folder under the composer switches projects, and the new-thread dialog lists your projects.
- Selecting text in a transcript keeps the rows that scroll out of view.
- Spinner symbols in terminals draw as text instead of emoji.

## 0.24.14 — 2026-10-09

- Type / for commands and skills, and @ to mention a file, in a structured thread
- Questions, plans and task lists from Claude get their own cards you can answer
- Esc stops a run, and the Up arrow brings back your last prompt
- Attach or drop any file, not just images
- Pin threads to keep them at the top of the sidebar
- New project can make an empty folder, open a local one or clone a repository
- Full access no longer shows a red warning
- The phone app can change a thread's model, send any file and pin threads

## 0.24.13 — 2026-10-08

- The usage popover is smaller: one line per limit, with how much is left and when it resets

## 0.24.12 — 2026-10-08

- Your phone can snooze threads and send photos to threads on this computer.

## 0.24.11 — 2026-10-08

- Settings, Phone shows a QR code that downloads the newest Android app.

## 0.24.10 — 2026-10-08

- Starting a thread from your phone in a folder that isn't a space yet works now.

## 0.24.9 — 2026-10-08

- The Android app now ships on its own, so a phone fix no longer means a desktop update.
- Settings, Phone, Get the app opens the Android app's releases.

## 0.24.8 — 2026-10-08

- From your phone, start a thread in any folder on the computer, not only in a space you already have.
- Shorter wording in the phone app's Settings.

## 0.24.7 — 2026-10-08

- Fixes pairing the Android app with this version of the desktop.

## 0.24.6 — 2026-10-08

- The reply box lines up with its buttons and matches the look of Settings.
- A failed read or command in a structured thread shows quietly instead of in red.

## 0.24.5 — 2026-10-08

- New Android app: pair your phone to follow threads, answer approvals and start threads from it. It updates itself.
- Structured threads queue messages sent during a run and pick up again after a usage limit resets.
- A structured thread can hand a task to another agent, which runs in its own thread under it.
- Structured threads and Settings have a cleaner look, with shorter descriptions.
- Terminal text stays readable on light themes.
- Snoozed threads and threads at work keep running.

## 0.24.4 — 2026-10-07

- Text files open editable in the viewer. Ctrl+S saves, and closing with unsaved edits asks whether to save or discard them.
- Activity in Settings, Usage now looks like Claude's /stats. It has a 7 days, 30 days or all time view, a heatmap, streaks, your favorite model, tokens per day and each model's share. Its figures now match /stats, cache included.
- Drop files on the composer or a thread's reply box to attach them.
- In text boxes, Ctrl+Backspace and Ctrl+Delete delete a word, and Ctrl+arrows move by word. Double-click selects a word and triple-click selects the line.
- The composer, the model menu, the dock's Files and Git tabs, the usage popover and the thread hover card have a new look. The hover card shows the thread's effort.
- Side panels slide in and out, and a new thread grows into the sidebar.
- Gemini is gone.
- Fixed resuming a Claude conversation whose folder was saved with a trailing slash.
- Fixed renaming a thread.
- Fixed a sidebar row staying highlighted when the pointer moved to another monitor.

## 0.24.3 — 2026-10-05

- Interrupting Claude with Esc or Ctrl+C now ends the thread's working state in the sidebar.
- A working thread you're not looking at fades back in the sidebar, and comes back to full under the pointer.
- A thread's hover card no longer shows up or sticks after the pointer leaves the window.

## 0.24.0 — 2026-10-04

- One thread shows at a time. The + button starts a new thread in the same folder, and it takes over the main area instead of opening beside the one you had.
- Files and diffs open in a card over the window. Esc or a click outside closes it.
- Ctrl+click an image in a terminal to open it over the window. Scroll to zoom, drag to move, double-click to fit.
- Subagents show in a thread's hover card. A thread stays working while its subagents run after its turn ends, and shells or artifact watches no longer count as subagents.
- Ctrl+K opens the command palette inside a terminal too.
- Clicking a thread you can see no longer scrolls the sidebar.
- Image previews no longer flicker while an agent works.

## 0.23.0 — 2026-10-04

- The sidebar is one list of threads. Each row shows its project's tag, its branch and its agent's mark. Hover a row for its details.
- Rows stay where they are. Drag a row to move it, and the list scrolls when you drag near its edge.
- Snooze and Settle sit on each row. A snoozed thread always comes back, at the top of the list, and Settings lists what is snoozed with a Wake now button.
- Opening a settled or snoozed thread no longer brings it back. Sending it a message does.
- Right-click menus are redrawn, with submenus that open on hover.
- The sidebar notices an agent you start by hand in a terminal, and follows a change of agent or model.
- Threads from archived projects moved to the Settled shelf.

## 0.22.0 — 2026-10-04

- HyprSpace is rebuilt as a native app: it starts faster, scrolls smoother and uses far less memory
- Your spaces, threads, theme and settings come over from the previous version
- Settle threads you're done with onto a shelf at the bottom of the sidebar, and threads untouched for 3 days settle by themselves
- Snooze a thread until later today, tomorrow, next week, or until its agent finishes
- New folders open through an in-app browser, with File Explorer or Finder one click away
- Drag threads onto panes, between rows and onto spaces, and drop files on a terminal to type their paths
- Appearance has theme previews, an interface font, diff colors, terminal line height and an animations switch

## 0.21.1 — 2026-09-28

- Cloning a repository lets you pick the folder, clone straight into an empty one, and open it in this thread or a new one
- The clone card shows real download progress, and a private repo fails with git's message instead of hanging
- Hovering an image in a prompt you haven't sent yet shows the image
- The sidebar's right-click menu stays on screen near the bottom of the window

## 0.21.0 — 2026-09-24

- Settings has a grouped sidebar and a new Defaults tab for each agent's model, effort and permissions
- General shows the version and updates in one place, and the About tab is gone
- The usage panel shows each plan's real limits, and the titlebar meter has Claude and Codex tabs
- A new intro lets you try folders, threads, the composer, panes and the palette before you start
- Search and New thread share one row in the sidebar, and New thread asks for a folder
- The command palette lists threads and hides archived ones, and the old multi-agent launcher is gone
- The Open button can open a folder in Explorer or Finder, and picking a target no longer launches it
- A new effort slider, an Ultrathink outline in the composer, and Opus 5.5 in the model list
- Fixed: Codex failed to start on Windows when an effort level was set
- Fixed: an agent installed while the app is open now shows up after Check again

## 0.20.7 — 2026-09-23

- Hover an [Image #N] or an image path in a terminal to preview it
- The paste tray labels each image with its [Image #N] and drops it when you erase the marker
- Claude panes save their history again when HyprSpace is opened from a Claude terminal

## 0.20.6 — 2026-09-23

- Pasted images show in an Attached tray on the pane, with a bigger preview on hover. Drag it anywhere or fold it down
- Right-click paste works with screenshots too
- Ctrl+click on [Image #N] opens the image again with newer Claude Code versions

## 0.20.5 — 2026-09-20

- A thread now reopens on the model it is actually using, so switching model with /model sticks after a restart.
- Model ids containing brackets, such as the 1M context models, are now passed to the CLI correctly.

## 0.20.4 — 2026-09-15

- New Appearance tab with a live preview of the app, a System, Light or Dark switch, and six themes that each have a light and a dark side
- Pick the interface font, diff colors (red and green, or blue and orange), and turn animations off
- The terminal font settings show a live sample

## 0.20.3 — 2026-09-15

- Git, VS Code and the agent CLIs are found again when the app is started by the installer or the updater

## 0.20.2 — 2026-09-15

- Open the current folder in VS Code or Cursor from the titlebar. The chevron picks the editor or opens the folder in Explorer
- Git features no longer fail with 'program not found' when git is missing from the app's PATH

## 0.20.1 — 2026-09-14

- A thread that runs for more than 30 minutes keeps counting instead of dropping back to "now" while the agent is still working.
- Sending a message while a thread is working no longer restarts its timer.
- New thread is now at the top of the sidebar. The folder button next to it opens a folder as a new space, which is what the old "Open new thread" row at the bottom actually did.
- MCP tool calls show the server and tool by name in a thread's activity line, like "lualink run_lua".

## 0.20.0 — 2026-09-12

- The MCP tab is gone. It could only show servers from one of the three places Claude keeps them, so it never matched what the CLI reported. Use claude mcp add instead.
- Each agent's permission modes now use the provider's own names: Bypass permissions and Plan mode for Claude, Agent and YOLO for Codex, YOLO mode for Gemini.
- A thread in a folder that is not a git repo no longer shows the folder name as though it were a branch.
- Dragging a divider between panes now moves the divider with your cursor instead of snapping into place when you let go.
- Faster launch: the sign-in library is no longer loaded at startup, cutting 18% of the code the app reads before it opens.
- Less work while agents are streaming: terminal output is batched to one frame and decoded once instead of on every chunk.

## 0.19.0 — 2026-09-12

- Threads in the sidebar now count up while they work and show a tick when they finish. A blue dot means one thing only: that thread is waiting on you.
- Fixed a thread that stayed on "Claude needs your permission" after you approved it, and one that kept counting forever after /clear.
- Drop files onto the composer to attach them, the same as dropping them into a terminal.
- Settings, Mobile is rebuilt around a live phone preview, with a bigger pairing QR and Tailscale setup for reaching your machine from outside your network.
- The Android app is rebuilt around spaces and a composer. Download it from Settings, Mobile.
- Spaces drag to reorder in the sidebar, and the fold no longer jumps when one opens.

## 0.18.1 — 2026-09-11

- Usage now shows your real limits as soon as the app opens, instead of waiting for an agent to take a turn
- The usage panel is redesigned, and the titlebar ring skips a limit that is already spent so it tracks one you can still act on
- Drag a space in the sidebar to reorder it, dropping above or below the one you land on
- The sidebar no longer repeats 'Clean working tree' under every space or counts open terminals

## 0.18.0 — 2026-09-11

- Threads and a composer: pick the model and effort, paste images, and start from one place
- Resume saved Claude and Codex sessions for a folder with one click
- Paste a repository link to clone it into a new thread
- Sidebar is one list of threads with archive, drag to reorder, and live agent state for every CLI
- Files and Git dock with commit and push, GitHub Desktop style
- Diffs, files, images and videos open as panes
- Resizable sidebar, dock and pane grid

## 0.17.2 — 2026-08-12

- Fullscreen is remembered per project. Maximize a pane in one project and it stays maximized when you switch away and come back — each project keeps its own.
- Proper loading states. Pane startup, image previews, the file tree and the pull-request dialog now show a real loader with elapsed time instead of bare text.

## 0.17.1 — 2026-08-05

- Fixed: with a pane maximized, opening an image with ctrl+click (or switching tabs at all) kept showing the terminal — the maximized pane now follows its tab strip, so images open and tabs switch while fullscreen.

## 0.17.0 — 2026-08-05

- HyprSpace no longer asks you to sign in. It runs the CLIs you are already signed into, on your own machine, so an account was never the point. Sign in from Settings > Account only if you want to.
- Anonymous usage stats, and a switch to turn them off in Settings > Terminal. One ping when the app starts, carrying a random install id, the version and your OS. Never your prompts, terminal output, file paths or project names, and never linked to an account.

## 0.16.0 — 2026-08-03

- Drag a pane and you now carry it. The pane you grabbed follows your cursor, and the slot it left reads as empty instead of a half-faded terminal.
- Images open in a real viewer: scroll to zoom anchored on your cursor, drag to pan, plus fit and 1:1 controls and +/-/0/1 shortcuts.
- Settings pages line up with their headings, and the Mobile away-address field is no longer squeezed into a truncated sliver.
- Linux: HyprSpace now ships as a self-updating AppImage plus a .deb.

## 0.15.1 — 2026-07-27

- Fixed "Update failed" when updating with panes open. The installer could not replace the app while your terminals' background processes still held its folder open, so updating now closes them first — your sessions are saved and come back on restart.
- Update errors now say what actually went wrong instead of just "try again".

## 0.15.0 — 2026-07-27

- The HyprSpace Android app is here. Scan the QR in Settings -> Mobile to see your spaces, mirror any terminal live, and type into it from your phone. Grab HyprSpace-android.apk below.
- Settings -> Mobile now lists every address this machine is reachable on, so you can pair over a VPN (Tailscale and the like) instead of only the local network.
- Added an "away" address that rides along in the pairing QR: the phone falls back to it when you are off your home wifi, and switches back on its own when you return.
- macOS builds are published again alongside Windows.

## 0.14.0 — 2026-07-27

- Automations rebuilt: every run now happens in a real Claude pane on your subscription — no API key needed, and the run is a normal tab you can watch
- Scheduled automations now fire on schedule every time, not just once per launch
- Stop and the time budget now actually end the agent, and runs never replay when the app restarts
- Early preview: pair your phone in Settings → Mobile to watch panes, usage, and automations

## 0.13.2 — 2026-07-27

- macOS: the close, minimise and zoom buttons are back. The window-state plugin was restoring a `decorated: false` saved back when the Mac build was frameless, which stripped the title bar every launch — and re-saved it on exit, so it could never recover on its own. Decorations are no longer persisted at all.
- Thanks to @iprincemax72-maker for tracking this one down.

## 0.13.1 — 2026-07-26

- Sidebar is quieter: the amber "needs you" label is gone — an agent waiting on you is already shown by the blue dot and the line underneath, and waiting rows now keep their timestamp like every other row.
- The primary branch is no longer marked with a blue pill. It simply reads brighter than its worktrees, with a small dot beside it.

## 0.13.0 — 2026-07-26

- Redesigned home: the four big action cards are now a single compact row, your spaces are a clean list with a "Continue" section for the ones you were last in, and the coloured folder tiles are gone in favour of the same neutral look as the rest of the app.
- Status dots on home now mean something — amber while an agent is working, blue when one needs you, green when a space is live.
- Usage meter: a limit window that has already reset no longer shows its old number (it was stuck at 100% in red); it now says so and updates on the next turn.
- Usage meter: weekly and monthly limits are no longer judged against a 5-hour clock, which was making them turn red far too early.

## 0.12.0 — 2026-07-26

- New sidebar: agents now appear as a live tree under each project and branch, showing what each one is working on and any sub-agents it spawns.
- Live usage meter in the titlebar — click the ring for your Claude session and weekly limits, plus Codex if you use it. Read from your local CLI, never from your account.
- Every pane now looks the same, with tabs everywhere, a Chrome-style new-tab button, and a right-click menu on tabs.
- Tidier titlebar: provider menus collapsed into submenus and the right-hand controls cleaned up.
- Editor fixes: maximize now fills the pane, long lines wrap, and closing a file with unsaved edits asks before discarding.
- Open spaces have a new icon, and panes no longer get random names.

## 0.11.18 — 2026-07-25

Files now open as real tabs in the grid instead of a cramped side editor — click any file in the Files panel and it opens beside your terminals. The right dock opens on Files by default, and the tree got a proper upgrade: per-filetype icons, git status colours with M/A/D badges, a highlight on files you already have open, and indent guides. Image paste and the [Image #N] links are much more reliable too. Removed the background Services feature; your Actions still work and just open in a pane.

## 0.11.17 — 2026-07-25

Fixed: opening an image tab from a single terminal pane no longer restarts the terminal (and its running agent) the first time — a React remount was recreating the PTY on the solo-to-tabbed transition. The pane now keeps its identity, so claude stays put.

## 0.11.16 — 2026-07-24

Fixed: opening an image (Ctrl/Cmd-click an [Image #N] marker) shows the image again instead of the terminal.

## 0.11.15 — 2026-07-24

macOS: the native window buttons (close / minimize / maximize) now appear in the top-left — they were being hidden on macOS 26.

## 0.11.14 — 2026-07-24

macOS now auto-updates automatically, like Windows — no more manual .dmg downloads. Also includes the macOS window close/traffic-light button fix.

## 0.11.13 — 2026-07-24

macOS: no more 'Couldn't reach the update server' toast on launch — the updater now treats a platform with no update channel as up-to-date, and only a manual 'Check now' surfaces a real error. Auto-checks stay silent on transient failures.

## 0.11.12 — 2026-07-24

Fixed: opening an image tab (or a new agent tab) in a single-pane slot no longer restarts the terminal when you switch back to it — the pane and its running agent stay alive instead of remounting.

## 0.11.11 — 2026-07-24

Ctrl+click Claude's [Image #N] markers in a terminal to reopen that pasted image in a viewer tab. macOS: fixed the top-left close / traffic-light buttons — clicking near the corner no longer starts a window drag instead of closing. Image paths in terminal output are also more reliably clickable now (wrapped paths + existence-checked).

## 0.11.10 — 2026-07-24

Paste images into any agent — copy an image and press Ctrl+V (or Alt+V) in a terminal; it drops in as a file the agent can read, now near-instant instead of taking seconds. New built-in image viewer: Ctrl+click an image path in output to open it as a tab (fit or 1:1). Settings now hides the New/Open/Commit/Actions bar for a cleaner screen.

## 0.11.9 — 2026-07-24

Cleaner sidebar toggle icon in the top-left: the left rail is solid while the sidebar is out and hollow once it's hidden, so the state reads at a glance.

## 0.11.8 — 2026-07-24

You can now fully hide the left sidebar: click the toggle next to the logo (top-left) to slide it away, and again to bring it back. Removed the old edge collapse handle and the wordmark for a cleaner top bar.

## 0.11.7 — 2026-07-15

Hide the review-dock toggle on the home screen — it did nothing there and only added clutter.

## 0.11.6 — 2026-07-14

- Sidebar Search is now a live filter: type to instantly narrow your projects, open spaces, and sessions by name. The Ctrl K chip still opens the full command palette.
- Files panel gained a "Find files" box — recursive filename search across the project; click a result to open it. Plus a cleaner, roomier tree that matches the app's look.

## 0.11.5 — 2026-07-14

- The sidebar is cleaner: projects expand to their sessions only — files moved fully into the dock's Files panel.
- The Files panel grew a real context menu: New file / New folder (inline, right in the tree), Copy path / Copy relative path, Rename, and Delete (with confirmation) — alongside the existing open-agent-here and Reveal options.

## 0.11.4 — 2026-07-14

- Sidebar now shows the provider logo on each agent session — Claude, Codex, Gemini, Grok, OpenCode — with its status as a small corner badge, like Orca.
- Sidebar polish: a clear rounded "selected" highlight, airier rows, more spacing between sections, and smoother fade-in hovers.

## 0.11.3 — 2026-07-14

- Fixed a major memory blowup: the app was starting every session in every space at once on launch, which could use many GB of RAM and freeze. It now only starts the space you actually open — launch is light and fast.
- Automations actually run now: fixed a bad launch command so an automation opens a real Claude session on your goal and finishes cleanly when the task is done.
- Editor restyled to a VS Code (Dark+) look — familiar syntax colors and selection.
- Smoother, cleaner sidebar: brighter headers, fade-in hover states, tidier badges.
- Terminal renders wide and ZWJ emoji at the correct width (no more mis-aligned lines).
- Refined, consistent scrollbars across the whole app.

## 0.11.2 — 2026-07-08

- Fixed flickering when dragging to reorder projects and open spaces in the sidebar. Drag feedback is now applied directly to the DOM, so moving a row no longer re-renders the whole rail.

## 0.11.1 — 2026-07-04

- Redesigned the terminal color-theme picker: each card is now a miniature terminal preview with centered theme names

## 0.11.0 — 2026-07-04

- Terminal color themes: pick from 9 schemes (Claude Code, One Dark, Dracula, Catppuccin Mocha, Tokyo Night, Nord, Gruvbox, Solarized) in Settings → Terminal — applies live to every pane
- Bundled JetBrainsMono Nerd Font: terminals now render identically on every machine, with proper powerline/status-line glyphs (no more tofu boxes)
- Terminal polish: theme colors now fill the whole pane (no edge bleed), scrollbar hides until you hover, roomier text padding

## 0.10.0 — 2026-07-02

- **First-run onboarding**: new installs get a short setup wizard that checks which agent CLIs are installed (with copyable install commands), sets the Claude permission mode and theme, and opens your first workspace. Replay it anytime from Settings, About.
- **New app icon**: the isometric cube on a dark tile, now consistent across the app, taskbar, shortcuts, and the website.
- **Automations reliability batch**: stopping an interactive automation no longer double-records history or fires a bogus "finished" notification; monthly+ cron schedules fire at the right time instead of immediately; scheduled automations now show "Scheduled, next run ..." instead of looking stuck; Codex sessions keep their sandbox and model settings across iterations; deleting a running automation cleans up properly; diff summaries only count what the run actually changed.
- **The editor never silently loses work**: unsaved changes are flushed to disk when you switch files, tabs, or views, unless you explicitly chose Discard.
- **Confirm dialogs are keyboard-safe**: Enter no longer triggers the destructive action while Cancel is focused, and plain terminals are no longer mistaken for running services when closing.
- **Usage numbers now match Claude's own /usage**: token headlines count input + output (cache re-reads shown separately), and the By-model list ranks by real usage.
- **Under the hood**: hardened process cleanup, safer OAuth callback reads, rename-safe git status parsing, size caps on large file scans, and pipe writes moved off the UI thread so a wedged agent can't freeze the window.
- The home-screen chat is retired, theme cards are simpler (default theme is now called Midnight), and copy has been cleaned up across Settings.

## 0.9.0 — 2026-07-02

- **Loops are now Automations** — same engine, clearer name, everywhere in the app.
- **Real cron schedules** — give an automation a full 5-field cron expression (`*/30 9-18 * * 1-5`) with a live "next run" preview, alongside the existing interval and daily options.
- **Run history** — every finished run is saved across restarts: status, iterations, duration, cost, and a "Past runs" list on the Runs tab with one-click access to each run's worktree.
- **Outcome at a glance** — when a run ends you get a notification with the result and a diff summary ("4 files · +120 −80"), shown in the status bar and history too.
- **Smarter failure handling** — failed iterations retry with backoff (5s/10s/20s); three failures in a row stops the run and alerts you instead of burning quota.
- **Codex upgrades** — automations on Codex now show a live structured transcript (commands, reasoning, output) and count tokens, so token budgets work for Codex as well as Claude.
- **Interactive mode for Codex & Gemini** — "In a terminal" automations aren't Claude-only anymore.
- **Redesigned automation editor** — backend picker with brand logos, segmented run/schedule controls, proper toggle switches, and grouped sections that match the rest of the app.

## 0.8.0 — 2026-07-02

- **Usage dashboard** (Settings → Usage): at-a-glance overview strip (total tokens, sessions, hottest rate limit with a live reset countdown), quota alerts when a rolling window crosses 80%, an all-time **"By model"** token breakdown for Claude, and token-based daily activity sparklines for Claude and Codex.
- **Usage loads progressively** — each provider's card streams in as its scan finishes (with branded skeletons), so the big Claude transcript scan no longer holds up the rest of the panel.
- **Streaming-safe emails** — account emails in Providers, Usage, and the home footer are blurred until clicked, and the settings sidebar shows just your name. Screen shares don't leak your accounts anymore.
- **Seamless terminal block art** — GPU (WebGL) rendering is now the default, so the Claude logo, progress bars, and box-drawing render as solid shapes at any line height. HyprSpace manages GPU per visible space (no context limits with many panes), and the renderer + line-height settings now actually persist across restarts (bug fix).
- **Editor: full screen & close** — new buttons in the editor header expand it over the whole workspace (Esc to exit) or close the file, with an unsaved-changes prompt.
- **"Don't ask me again"** on the close-running-pane confirmation — restore hidden dialogs anytime in Settings → Workspace.

## 0.7.1 — 2026-07-01

- Grok and OpenCode now appear in every launch surface — the titlebar "New" menu, the right-click "Open … here" menu, and the home-chat agent spawner. They were reachable but missing from a few of these menus in 0.7.0.

## 0.7.0 — 2026-07-01

- Added Grok (xAI's Grok Build CLI) as a first-class provider — launch it in terminal panes and the multi-agent launcher, run it in Loops, and see it in Providers & Usage. Uses your own `grok` login or XAI_API_KEY.
- New Usage panel in Settings: per-provider tokens, sessions, and rate limits with a token in/out/cache breakdown and a cleaner activity view — all read from each tool's local files, nothing leaves your machine.

## 0.6.2 — 2026-07-01

- macOS: fixed Claude, Gemini, Codex, and OpenCode showing as "not installed or not on PATH" — HyprSpace now adopts your real login-shell PATH, so provider detection, the home chat, and Loops all find the CLIs.
- Terminal: smoother resizing for Claude panes — throttled live reflow plus a full alt-screen repaint, so dragging no longer leaves smeared or duplicated rows.

## 0.6.1 — 2026-07-01

- **Sharper terminal text** by default — the crisp DOM/ClearType renderer, a cleaner default font (JetBrains Mono), and a solid block cursor.
- New **Line height** dial (Settings → Terminal) to tune row spacing live.
- Optional **GPU rendering** toggle (Settings → Terminal) — WebGL draws block art (logos, progress bars) seamlessly, at a slight cost to text sharpness. Off by default.
- More breathing room — extra horizontal padding so terminal text isn't flush against the pane edges.
- **Smoother under heavy output** — moved the scrollback search-indexer off the hot render path so firehose output doesn't drop frames.

## 0.6.0 — 2026-07-01

- **Actions** — the old Startup tab is now Actions: project-scoped commands you run on demand from the top-bar Actions menu, the command palette, or a keybinding. Auto-run when a project opens or a worktree is created is now opt-in per action (no more surprise re-runs).
- **Embedded preview** — give an action a Preview URL and it opens a docked in-app browser, so you can watch your dev server come up without leaving HyprSpace.
- **Layout picker** — choose how panes tile from a new titlebar button.
- **OpenCode** is now available in Settings → Providers.
- **Live git status** — Push / Commit / Create PR now show progress right on the button (Pushing… → Pushed) instead of finishing silently.
- **Fixes** — the sidebar project/space close (✕) button no longer jumps on hover; terminal block-art (the Claude logo, progress bars) renders cleanly without gaps.

## 0.5.15 — 2026-06-30

- Loops: new "Claude (subscription)" backend — run loops on your logged-in Claude, no API key needed.
- Loops: new "Interactive terminal" mode — a real Claude /goal session you can answer in, with a notification when it needs you; the Runs tab now shows the agent's actual responses.
- OpenCode added as a provider — launch opencode panes, use it as a headless Loops backend, and see it in Settings → Providers.
- Pane layout picker — a titlebar button to rearrange panes (columns, rows, 2-top-1-bottom, 1-left, ...), remembered per space.
- Create PR and Initialize repository are now full editable dialogs (title/body/base/draft; repo name, branch, .gitignore, README, optional GitHub create + push).
- Loops Manage redesigned into collapsible, sectioned cards; calmer status badges + running-loop card; settings lock while a loop runs.
- Sidebar tidy-up: loops moved into the Loops page (count on the nav); footer is just Settings.

## 0.5.14 — 2026-06-29

- "Claude (hooks)" loops now wait until Claude has finished booting before sending the prompt (the old fixed delay was too short on heavier Claude setups, which left the loop stuck on iteration 1), and the loop log now shows Claude's live terminal output so you can see what it's doing.

## 0.5.13 — 2026-06-28

- The "Claude (hooks)" Loops backend now works end to end: it drives a real interactive Claude session on your subscription (no API key) and loops until your until-check passes, the sentinel appears, or it hits max iterations. (It was hanging on startup before — the headless terminal now answers Claude's TUI queries and skips the trust/permission prompts.)
- Fixed: stopping a Claude-hooks loop could freeze the whole app ("Not Responding") — PTY teardown now happens off the UI thread, so Stop is instant.

## 0.5.12 — 2026-06-28

- New "Claude (hooks)" Loops backend: run a loop on your Claude subscription with no API key. It drives a real interactive Claude session via a Stop hook that keeps going until your until-check passes, the sentinel shows up, or it hits max iterations — plus an optional /goal mode that uses Claude's built-in goal loop.
- macOS: you can now drag the title bar to move the window and double-click it to maximize (fixes a Tauri overlay-titlebar quirk).

## 0.5.11 — 2026-06-28

- Right-click a project or open space in the sidebar for a context menu — rename, open its folder, copy its path, or remove it
- The sidebar no longer starts with a default "Home" project; it begins empty so you add your own projects and spaces
- Fixed: adding or editing an MCP server could wipe ~/.claude.json if the file was mid-write or invalid — it's now read safely and written atomically
- Fixed: restarting a background service no longer shows it as stopped while it's actually still running

## 0.5.10 — 2026-06-27

- Redesigned the theme picker in Settings — each theme is now a card with a live mini-preview of the app rendered in that accent, plus a short hue description
- Keyboard shortcut hints now use the proper Mac modifier keys (Command/Shift/Option) on macOS instead of Ctrl

## 0.5.9 — 2026-06-27

- The multi-agent launcher is now a full-page launchpad instead of a cramped dialog — more room to set your folder, grid size, and agent mix
- New live layout preview shows exactly how your terminals will tile, with each cell marked by the agent that will run there
- Agents now show their real brand logos and a one-line description, alongside the same quick-fill, presets, and permission controls

## 0.5.8 — 2026-06-27

- Refreshed terminal look: a softer T3-style color palette, a background that blends into the app, and crisp native text
- Ctrl+scroll now zooms terminals both in and out (it only zoomed one way before)
- Terminal panes stay evenly sized after maximizing and restoring
- Fixed a rare blank screen on launch where the app could hang while restoring your last session
- Agent panes are named after their folder now, with optional AI task-naming you can turn on in Settings

## 0.5.7 — 2026-06-27

- The launchpad now shows each tool's real logo (Claude, Gemini, Codex, WSL) instead of generic icons
- Smoother sidebar: the file tree opens cleanly without the jumpy pop, and collapse/expand is more fluid
- Loops: a live runs view, and your loops now appear in the sidebar with live status and progress

## 0.5.6 — 2026-06-27

- New launchpad: the empty-space view is now a launch hub with app-style icons for Claude, Gemini, Codex, WSL and Terminal, a 'launch several agents' shortcut, and one-click saved presets
- Cold-launching panes show a 'Starting…' spinner while the shell or agent boots, instead of a blank black screen

## 0.5.5 — 2026-06-26

- Maintenance release to verify the new in-app update experience (progress bar + clear Downloading/Installing/Restarting status)

## 0.5.4 — 2026-06-26

- A cleaner update flow: a progress bar and clear status (Downloading, Installing, Restarting) while updating, instead of plain text
- If an update fails, it now shows the error with a Retry button

## 0.5.3 — 2026-06-26

- Fixed a glitch where the focused terminal pane could lose its header or shift its content
- Better multi-pane layouts: panes now split into balanced rows (7 becomes 4 + 3) instead of an unusable grid
- Updates jump straight to the newest version in one step, even when you're several releases behind
- A 'What's new' note now appears in notifications after the app updates

## 0.5.2 — 2026-06-26
- New cube logo + app/installer icon, and website favicon
- Smooth animations across the sidebar, file tree, Loops, and presets
- Removed the bottom status bar
- Internal: split the styling and dev-cockpit code into focused modules

## 0.5.1 — 2026-06-26
- Square terminal panes (dropped the rounded corners)

## 0.5.0 — 2026-06-26
- Multi-agent launcher — fan out many agents in a folder at once, with saved presets
- Integrated code editor with a file tree (open, edit, save / autosave)
- Loops backends: run on an Anthropic API key (kept separate from your subscription), Codex, or Gemini
- Refined the UI toward a calmer, T3-style look
