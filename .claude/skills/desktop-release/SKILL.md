---
name: desktop-release
description: Release a new InMargin desktop version (Mac dmg + Windows installer + in-app update manifest) and verify the update reaches installed apps. Use when bumping the desktop version or when the release workflow stalls or fails.
---

# Desktop release

## Steps

1. Bump the version in **both** `apps/desktop/src-tauri/tauri.conf.json` (`version`) and `apps/desktop/Cargo.toml`
   (`[workspace.package] version`). The workflow keys off tauri.conf.json; the binary reports Cargo's.
2. `cargo test -p inmargin-core` (apps/desktop) and the e2e (skill `desktop-e2e`) on both hosts.
3. Commit and push to main. `.github/workflows/desktop-release.yml` runs only when tauri.conf.json changed and
   `v<version>` doesn't exist yet: `release` (macOS, signed + notarized dmg, `InMargin.app.tar.gz` + `.sig`),
   `windows` (NSIS installer + `.sig`), then the manifest job writes `latest.json` (darwin-aarch64, windows-x86_64).
4. Watch: `gh run list -w "Desktop release" -L 3`, `gh run watch <id>`.
5. Check the release has: `InMargin.dmg`, `InMargin-setup.exe` (fixed names: the site links
   `releases/latest/download/…`), versioned copies, both `.sig`, and `latest.json`.
6. Verify a real update on Windows: install the previous installer, start it (as a release, `.cmd` with
   `INMARGIN_DEBUG=1` to get the door), `POST /update/check` → newer version seen → `POST /update/install` →
   the process relaunches as the new version.

## Gotchas

- **Mac runners**: `macos-14` is retired and `macos-15`'s queue left the job unassigned twice. Use `macos-latest`. A
  job stuck in "queued" for >10 min is a runner problem, not your build: cancel and re-run, or change the label.
- **Updater key**: the packages and `latest.json` are signed with `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)` (GitHub
  secrets); apps check it against `plugins.updater.pubkey` in tauri.conf.json. Lose the key and installed apps can
  never update again. Never change the pubkey casually. Its local copy is listed in `CLAUDE.local.md`.
- Updates only reach apps that already have the updater (≥ 0.3.0); older installs need one manual download.
- Dev builds never update themselves (`update.rs`: skipped when `config::DEV`). The check runs 15 s after start, then
  every 6 h.
- Windows installs passively (`installMode: "passive"`) and the app restarts itself afterwards.
- `cargo install tauri-cli` picks the newest 2.x, which can need a newer rustc than the host has: pin
  (`--version 2.11.5` worked) when building locally.
- Windows installer is not code-signed (SmartScreen warns). Free option later: SignPath Foundation (slow approval).
- `apps/desktop/scripts/release.sh` (Mac) also tars and signs the `.app` for the updater only when
  `TAURI_SIGNING_PRIVATE_KEY` is set: without it there is no Mac update package.
- After a release, update the site copy if it names versions or platforms (`apps/site/src/App.tsx`, `public/llms.txt`).
