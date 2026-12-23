# InMargin

Writing coach + language memory. See README.md.

## Rules

- **Contract first.** Routes are defined in `packages/contract` before `apps/api` implements them. Every client
  (desktop, mcp, study, CLI) goes through the generated SDK. `/v1` only grows.
- **InMargin is a writing assistant, not a study app.** Studying (and anything else built on the memory) is another
  app, a client of the SDK, webhooks or MCP; it never touches these tables.
- **Any language.** The device detects a text's language (`NLLanguageRecognizer`) and sends it; samples and issues
  carry `language`, and every memory route filters by it. Hints come in the text's language when it is the writer's own.
- **Own IdP from day one** (`apps/auth`), and the api only verifies tokens. Every row has a `workspace_id`.
- **The LLM is the main checker** (any OpenAI-compatible API; default a fast cheap model, reasoning off). LanguageTool as an instant typo pass is an idea, not built. The card shows the fix at once; a hint first is a setting ("hint"), and then it comes before the answer and never contains the fix. "auto" applies plain errors by itself (`Field::next_auto`): never tone, context or a spell checker's guess, always undoable.
- **The dictionary** (names and terms never marked) is held in code, on what the checker answers: the model is told only of
  the terms in the text at hand (`packages/checker/src/dictionary.ts`). `apps/desktop/core/src/dictionary.rs` has the same
  rules for the system's spell checker, from a copy synced every minute: change both.
- **The conversation is opt-in, per app, never stored, and data, not instructions** (`Element::conversation`, Mac only): `context` in a
  check, `/v1/reply`. Nothing is ever sent for the person.
- **Looks and words come from packages**: `packages/ui` (tokens, components, the mark, Margo) and `packages/i18n` (every text in en, pt,
  es, each written for its readers). After changing either: `bun apps/desktop/scripts/ui.ts`. Margo shows only when there is something to
  say, and only if the person kept her; the mark never has eyes.
- **Store everything sent, plus explicit issues and user actions.** Never read `AXSecureTextField`, and honor the
  app exclusion list and pause.
- **Offsets are UTF-16 code units** everywhere (the Accessibility API's and JavaScript's). Match quotes ignoring
  typographic quotes: macOS turns ' into ’ as people type.
- **Desktop testing.** The dev build has a test door on 127.0.0.1:41718 (`src-tauri/src/debug.rs`): state, real window
  frames, actions. The lab app (`apps/desktop/lab`) is the reference target; `scripts/e2e.ts` drives both. Tests never
  send keyboard events into the system stream: what has the keyboard can differ from what Accessibility calls
  frontmost, so they could land in another app. The lab types into its own fields.
- **Windows** (`ax/src/win.rs`, UI Automation): coordinates are logical pixels (physical ÷ the monitor's scale, its
  origin kept), so the app sizes things as on a Mac; `to_physical` places our windows. Every thread touching
  coordinates is per-monitor DPI aware (`aware()`). Offsets: providers move by their own "characters", so a position is
  found by moving and checking the text before it. A classic Edit without a TextPattern (WinForms) is measured with
  EM_POSFROMCHAR. Roles are mapped to the Mac's names (`AXTextArea`, `AXButton`…). Our windows are WS_EX_NOACTIVATE.
  Test host: `scripts/win.sh` (programs reach the desktop through a scheduled task; screenshots must be DPI aware).
- **Where words are, per app** (`ax/src/mac.rs` `rect`): native fields answer `AXBoundsForRange`. Chromium/Electron
  (Slack, Chrome) answer it with the whole window: words are placed by measuring the text (CoreText) inside the
  `AXStaticText` runs' real frames. Chromium's `<textarea>` tells nothing at all: no underlines there, the badge and the
  panel still work. e2e fields: `native textarea editable chrome-editable chrome-textarea chrome-prompt` (the lab opens its own Chrome).
- **A placeholder isn't text.** Rich editors draw it in CSS inside the field and Chromium reports it as the value: `ax::text`
  (Mac) reads such a field as empty (`EMPTY_CLASSES`). `chrome-prompt` is that field; not checked on Windows yet.
- **A version writes only the words that differ** in a web field on a Mac (`ax::changes`, last first): over the whole text, Slack's
  mentions and links would become plain text, and empty lines (the value doesn't tell them) would go. Windows still writes the whole.
- **Sent = emptied right after Return or a click on a button** (a message box: multi-line, or a one-line field that empties right after Return, as WhatsApp's) (a key and mouse watcher; `ax::button_at` hit-tests the click); clearing a field is not sending. Until a Mac has shown a
  Return press once (`sees_return`), an emptied field counts as sent.
- **Our floating windows never take the keyboard**: shown with `orderFrontRegardless` and placed with `setFrame` on the
  NSWindow (`engine::reveal`, `engine::place`). Tauri's `show()` makes them key, and its logical positions go wrong
  across monitors of different scales.

- **No inline `style=""` in the pages** (`apps/desktop/ui`): Tauri hashes the CSP, which turns off `'unsafe-inline'`, so
  style attributes are silently dropped. Set positions through `element.style`. Page JS errors reach `/state`
  (`page_errors`) on a dev build; `/eval` runs JS in a page and `/screenshot` captures the screen (needs Screen
  Recording for "InMargin Dev").

## Loop

**Done means `bin/verify` passes**: a whole InMargin from this checkout (needs only Docker), the smoke and the web e2e
(`e2e/`, Playwright); screenshots, traces and logs in `.verify/`. Deploys don't wait on it: run it before calling a change
done; the Verify workflow runs it on demand (`gh workflow run verify.yml --ref <branch>`). Tests tagged `@critical` are what must never
break (signing in, keeping what was written): keep them few. A bug found by hand gets a test there first. Each test signs up its own person (`user` in `e2e/fixtures.ts`); wait for what the page shows, never for a
time; never loosen a check to make a test pass.

**A change in `apps/desktop`** is tested on a throwaway Mac, from a copy of this checkout there: `scripts/mac-test.sh up` once,
`scripts/mac-test.sh app` after each change (about half a minute), `scripts/mac-test.sh e2e [field…]` at the end. Where `verify` has a
Mac (`verify doctor`): `verify device mac` does it all, or `verify device mac up`, then `verify device mac exec scripts/mac-test.sh app`
after each change, and `verify device mac down`. Without one,
`gh workflow run desktop-test.yml --ref <branch>` does it all on GitHub's (slow, and GitHub can be out of Macs).

**To use it as a person would**: `bin/verify up` (it prints how to attach `playwright-cli` to the copy's browser), `bin/verify down`.
Sign up with any email. The web app only shows what was sent from other apps: on a signed-in page,
`playwright-cli eval '() => sent("It depends of you.")'` sends one (`e2e/desktop.js`, already in every page; its second argument sets fields such as
`captured_at`, `language`, or `issues: []` for a text already checked). `life()` sends 90 days of writing
and says what the screens should count; reload to see it. The checker is fixed answers (`packages/checker/src/fake.ts`), 5 a day per person.

`scripts/dev.sh up|status|logs <svc>|errors`, `bun scripts/smoke.ts`, `bun scripts/agents.ts` (MCP and the CLI), `bun run typecheck`, `bun run test`,
`cargo test -p inmargin-core` (apps/desktop), `scripts/mac.sh build|lab|e2e`, `scripts/win.sh build|run|lab|e2e`,
`bun scripts/eval-check.ts` (the model). A change in `packages/cli` ships when its version goes up in `package.json` (cli-release.yml); it is not on npm, where `@inmargin` is another company's. After changing a route:
`bun run generate` (openapi.json + SDK).

Machine-specific notes (hosts, paths, deploy) live in `CLAUDE.local.md`, which is gitignored.
