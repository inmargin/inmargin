---
name: desktop-e2e
description: Build, run and end-to-end test the InMargin desktop app on the Mac and Windows test hosts (labs, test door, tunnels, screenshots). Use after any change under apps/desktop, or when debugging what the app does in a real field.
---

# Desktop e2e (Mac + Windows)

Hosts come from `.env.local` (gitignored): `MAC=user@host`, `WIN=user@host`, `DEV_HOST=` (the address the test hosts reach
this machine at). Machine notes live in `CLAUDE.local.md`.

## Loop

1. Backend up with offline answers: `scripts/dev.sh up`, then `LLM_PROVIDER=fake scripts/dev.sh restart api worker`.
2. Mac: `scripts/mac.sh build` → `scripts/mac.sh lab` → `scripts/mac.sh e2e`.
3. Windows: `scripts/win.sh build` → `scripts/win.sh run` → `scripts/win.sh lab` → `scripts/win.sh e2e`.
   First time only: `scripts/win.sh setup` (VS Build Tools + rustup from their official installers).
4. Look, don't guess: `scripts/win.sh shot /tmp/x.png`, or the dev app's `/screenshot`; `scripts/*.sh logs`.

The dev build ("inmargin Dev") has a test door on 127.0.0.1:41718 (`src-tauri/src/debug.rs`: `/state`, `/eval`,
`/screenshot`, `/dpi`, `/welcome`, `/update/check`); the lab answers on 41717. Tunnels: Mac 41718/41717 locally,
Windows 41728 (app) / 41727 (lab). e2e fields: Mac `native textarea editable chrome-editable chrome-textarea`,
Windows `native rich chrome-textarea chrome-editable` (`LAB_FIELDS`, `LAB_APP`, `CHROME_APP`, `TARGET=windows`,
set by `win.sh e2e`). Run one step at a time with the args `scripts/e2e.ts` accepts.

## Gotchas

- **Never send keyboard/mouse into the system stream on the person's Mac** (they work on it). Tests type through the
  lab's own door (posts to one window). What has the keyboard can differ from what Accessibility calls frontmost.
- **Windows GUI over SSH is invisible**: SSH runs in another session. Anything with a window starts through a
  scheduled task under `\inmargin\` (`win.sh run|lab|open`). Never touch tasks outside `\inmargin\` on that host.
- **PowerShell over SSH**: send `-EncodedCommand` (UTF-16LE base64); inline `-Command` gets mangled, and errors come
  back as CLIXML unless wrapped in `& {…} *>&1 | Out-String` (what `win.sh ps` does). winget fails over SSH: use the
  official installers.
- **Windows screenshots must be DPI aware** (the host is 4K at 200%): a plain PowerShell capture grabs a quarter of
  the screen and looks like "coordinates are halved". It wasn't the coordinates.
- **Release builds have no test door.** To drive an installed release, start it from a `.cmd` that sets
  `INMARGIN_DEBUG=1` (env set in a PowerShell launcher didn't reach it).
- **Don't `pkill -f <pattern>`** when the pattern also matches your own shell's command line: it kills your shell
  (exit 144). Kill by PID; check tunnels with `curl -s -m 2 http://127.0.0.1:<port>/state`, not `pgrep -f`.
- **Mac permissions survive rebuilds only with a stable signature**: `apps/desktop/scripts/dev-build.sh --setup` once
  per Mac; renaming the cert resets Accessibility/Screen Recording.
- **Windows text quirks** worth knowing before "fixing" offsets: RichEdit adds a trailing `\r`; Chromium reports an
  emptied field as U+FFFC; WinForms Edit has no TextPattern (EM_POSFROMCHAR fallback).
- **Bottom-of-screen placement** uses work areas (taskbar excluded): `screens()` returns them.
- Cross-compiling `src-tauri` from Linux fails (ring needs the MSVC toolchain): build on the Windows host.
- Pages can't use inline `style=""` (CSP); JS errors show up in `/state` → `page_errors`.
- **A Windows screenshot whose taskbar clock is old means the display slept**: the frame is stale, and Chrome then
  treats its page as hidden and throttles its timers (the lab's Chrome page stops taking commands: "lab has ''").
  The lab starts Chrome with `--disable-backgrounding-occluded-windows --disable-renderer-backgrounding
  --disable-background-timer-throttling --hide-crash-restore-bubble`; a page started before that needs
  `/chrome/close` + `/chrome/open` on the lab's door.
- **`win.sh build` from another checkout (an A/B run of an older commit) leaves newer mtimes on the VM**: syncing your
  tree back then gives older files, cargo calls them up to date and links the old code. After an A/B, run
  `cargo clean -p inmargin-ax -p inmargin` there; check `build.log` says `Compiling inmargin-ax`. `win.sh build | tail -1`
  printing nothing means the build failed: read `build.log`, don't trust the next `run`.
- **e2e assumes the real model**: with `LLM_PROVIDER=fake` the planted `I’m agree` (curly quote) isn't found and ~7
  steps fail. The smoke is the one that wants fake.
- **Writing into WebKit fields (Safari, Mail, web views)**: they accept `AXSelectedText` and ignore it. `ax::replace`
  uses WebKit's `AXTextOperation` on the selection's marker range, type `TextOperationReplacePreserveCase` with smart
  replace off: plain `TextOperationReplace` capitalized every word (`I’m agree` → `I Agree`). Setting the whole
  `AXValue` of a web field flattens its line breaks and formatting: never done there.
- **Chromium (Slack, Chrome, Electron) applies a new selection a moment later**: read right after setting it, it is
  still the old one. A check that the selection holds the words must poll briefly (`selected_is`). The Mac e2e covers
  the lab's Chrome fields by default (`scripts/mac.sh e2e`); a run on native/WebKit fields alone misses this.
