# OpenAgentd Fork: handover notes for the next assistant

Last updated: 2026-12-06. Read this together with `FORK.md`, which lists the user-facing changes, the file table and the build steps.

## What this is

A private fork of [lthoangg/openagentd](https://github.com/lthoangg/openagentd) v3.67.0 (Apache-2.0), an agent app with a Rust backend (`appv3`, binary `agentd`), a Tauri desktop app, a Tauri Android app and a React web UI.

- Repo: `github.com/Abdelhayali/openagentd-fork` (private), branch `main`. Push with `git push origin HEAD:main`.
- Local checkout: `D:\openagentd-fork`.
- Commit as `git -c user.name=Abdelhayali -c user.email=273542685+Abdelhayali@users.noreply.github.com commit`.
- End every commit message with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## What the user asked for, and what is done

| Request | State |
|---|---|
| Approve edits before they run: modes ask / partial / auto | Done. `appv3/crates/agent/src/approval.rs` and `appv3/crates/core/src/fork_policy.rs` (`fork.yaml`). UI: Settings → Blocked files. |
| Project folder lock | Done. `appv3/crates/tools/src/denied.rs` (`outside_project`). |
| Own relay instead of the official cloud with Google sign-in | Done. `relay-server/` (crate `openagentd-relay`), with the device sign-in approved by an admin password. |
| Reachable from outside the home network | Done with a Cloudflare quick tunnel. |
| Runtime relay address | Done. `native/cloud/src/endpoints.rs` reads `relay-url.txt`. Desktop: a setting box. Phone: a box on the sign-in screen. |
| Separate app name and data, so it runs next to the original | Done. "OpenAgentd Fork", IDs `dev.abdelhay.openagentd.fork` / `dev.abdelhay.openagentd.forkmobile`, folders `~/.config/openagentd-fork` and so on. |
| Easy joining: only the relay URL and password, no "Review" step and no code to compare | Code done in commit `cbfcdcbdd`. See the open item below. |

## Auto-approve (the latest change)

- **Where:** `appv3/crates/api/src/cloud/signer.rs` → `fork_auto_approve_loop()`, started once from `cloud::start()` in `appv3/crates/api/src/cloud/mod.rs`.
- **How it works:** every 3 seconds, if this computer is a signer, it lists pending join requests. For each one it runs `approve_begin` and then `approve_confirm`, granting the roles the device asked for (not signer). If a request fails or times out (about 3 minutes), it is rejected.
- **Switch:** `auto_approve: true|false` in `fork.yaml`. It defaults to true and has no UI.
- **Why it's acceptable:** a device only reaches the pending list after the relay's `/device` page accepted the admin password.
- **The phone side needs no change:** `flows::join_with_code` waits for the signer, reveals its code and waits for the roster by itself.

## Open items / next steps

1. **Install desktop 3.67.1.** The file is `D:\openagentd-fork\release\OpenAgentd-Fork_3.67.1_x64.msi`.
   - `msiexec` returned 1602 twice, because the UAC prompt was cancelled; the user works through AnyDesk from a phone, and AnyDesk often can't show the secure desktop. The user must run it at the PC and tap Yes.
   - The PC still runs 3.67.0.
   - Before installing, stop only the processes under `C:\Program Files\OpenAgentd Fork\`, never the original `C:\Program Files\OpenAgentd\`.
2. **After the install, check that the phone joins.**
   - Get the local API port and token from `%LOCALAPPDATA%\dev.abdelhay.openagentd.fork\logs\handshake.json`.
   - Call `GET http://127.0.0.1:<port>/api/cloud/pending` and `/api/cloud/devices` with `Authorization: Bearer <token>`.
   - The `android` request should move from pending to devices. Look for `fork_auto_approved` in `~/.local/state/openagentd-fork/logs/app/app.log`.
   - Two old android requests are pending; the stale one should be rejected after its timeout.
3. **Not tested yet:**
   - A live approval card in a real chat (Ask mode, with a patch or shell call).
   - The phone app end to end.
4. **Known small issue:** port 4181 ("direct" LAN connections) clashes with the original app when both run (`cloud_direct_bind_failed`). Relay connections still work.
5. **Optional:** a fixed relay address with a named Cloudflare tunnel (steps in `FORK.md`). The user needs a Cloudflare account and a domain.

## 3.67.3 features (2026-12-08)

| feature | where |
|---|---|
| `send_file` tool: the agent sends a file; the chat shows a card with picture preview, Open and Download (phone: share sheet). Files outside the work folder are copied to `<folder>/.sent/`. | `appv3/crates/tools/src/send_file.rs`, added in `agent/src/agent.rs`; UI `web/src/components/ToolResult/SendFileResult.tsx`, shown inline from `ToolCall/index.tsx` |
| Reply speed: generation tok/s and prefill tok/s under each reply (live and from history) | `agent/src/streaming.rs` (`extra.ttft_ms`, `generation_ms`, `speed`), `hooks/publisher.rs` (usage event `metadata.speed`), `web/src/utils/messages.ts`, `stores/useAgentStore/sse-usage.ts`, `AssistantTurnFooter.tsx` |
| Context size follows the loaded model: a local server with one model sets `local:*`; the registry query refetches every 30 s | `providers/src/registry.rs` (`learned_context`), `api/src/providers.rs`, `web/src/queries/useAgentSettingsQueries.ts` |
| Voice: mic button next to Send (Android: system voice dialog via `fork_listen`; desktop: browser recognition or record → `/api/fork/transcribe` → `FORK_STT_URL`, default `http://127.0.0.1:8090/v1`, OpenAI `audio/transcriptions`, e.g. whisper.cpp server — **not installed yet**); read replies aloud; language Auto / Arabic / English | `web/src/lib/fork-voice.ts`, `web/src/components/composer/ForkVoice.tsx`, `mobile/android-plugin/android/src/main/java/ShellPlugin.kt` (`listen`), `mobile/android-plugin/src/android.rs`, `mobile/src-tauri/src/lib.rs` + `build.rs`; permissions-policy `microphone=(self)` in `api/src/middleware.rs` |
| Work folder row in the + menu (opens the folder picker; a chat keeps its folder, so a new folder starts a new chat) | `web/src/components/composer/ForkQuickToggles.tsx` |
| Memory updates itself after every reply: `user.md` (about the user) and `projects/<folder>.md` (how the project runs). Switch: `memory_update` in `fork.yaml` and the + menu | `agent/src/hooks/fork_memory.rs`, wired in `agent/src/session/turn.rs` |
| Models & computer (+ menu): load / stop DualGPU launcher models and see GPU, RAM, CPU, from the phone too | `api/src/routes/fork.rs` (`/api/fork/launcher/*`, `FORK_LAUNCHER_URL`, default `http://127.0.0.1:7860`), `web/src/components/composer/ForkComputerDialog.tsx` |

## 3.67.4 features (2026-12-09) — app renamed **Rafiq** (رفيق)

Name shown: `productName`/window title in both `tauri.conf.json`, Android `strings.xml`, `web/index.html`, `web/src/lib/window-title.ts`. The bundle identifiers and the config folder (`~/.config/openagentd-fork`) are unchanged so data and upgrades carry over; the MSI `upgradeCode` is pinned to the old one (`69b32ab1-…`) so the Rafiq MSI replaces OpenAgentd Fork.

| feature | where |
|---|---|
| Read-aloud speaker button next to Copy under every reply | `web/src/components/AssistantTurnFooter.tsx`, `web/src/lib/fork-voice.ts` (`speak(..., onEnd)`, `isSpeaking`) |
| Memory used in the same chat: the `<openagentd_memory>` block is rebuilt every turn; more eager memory prompt; + menu → Memory (edit About me / Preferences / pages) | `agent/src/session.rs` (`memory_context`), `agent/src/hooks/fork_memory.rs`, `api/src/routes/fork.rs` (`/api/fork/memory`), `web/src/components/composer/ForkMemoryDialog.tsx` |
| `past_chats` tool: list / search / read earlier chats (sub-agent chats left out) | `agent/src/tools/past_chats.rs`, added in `agent/src/agent.rs` |
| Proactive email + calendar assistant ("dot"): + menu → Assistant. IMAP with app password (Gmail/Outlook/Yahoo/iCloud auto host) and private iCal link. Briefings at set times (default 07:30, 13:00, 18:30) and a heads-up N min before each meeting, as scheduled tasks named "Assistant" → one Assistant chat with notifications. Tools `email_list`, `email_read`, `email_draft` (saves to Drafts, never sends), `calendar_events`. Secrets stay in `~/.config/openagentd-fork/assistant.json`; GET returns flags only | config `core/src/fork_assistant.rs`; IMAP `tools/src/fork_mail.rs`; iCal `tools/src/fork_calendar.rs`; tools `tools/src/fork_assistant_tools.rs`; engine `api/src/fork_assistant.rs` (`run_loop` started in `api/src/cloud/mod.rs`); routes `/api/fork/assistant` (GET/PUT), `/assistant/test`, `/assistant/brief`; UI `web/src/components/composer/ForkAssistantDialog.tsx` |

Not verified yet: a real IMAP login and iCal feed (needs the user's app password and link), on-device voice.

## Relay (running on the PC)

- **Folder:** `D:\openagentd-relay`. It holds `openagentd-relay.exe`, `cloudflared.exe`, `admin-password.txt` (secret: never print it in logs, commits or web requests), `relay-state.json` (accounts, devices, pending requests), `tunnel.log` and `relay-url.txt`.
- **Restart:** `START-RELAY.bat`, which runs `start-relay.ps1`. It starts the relay on `127.0.0.1:8787` and a quick tunnel, then writes the new `https://….trycloudflare.com` address to `relay-url.txt` and copies it to the clipboard.
- **The address changes on every tunnel restart.** The new address must go into:
  - `~/.config/openagentd-fork/relay-url.txt`, or the desktop Settings box;
  - the phone's Relay address box.
- **Current address:** `https://percent-findarticles-voting-dairy.trycloudflare.com`.
- **Admin page:** `<relay>/device`, where you enter the code shown on the device plus the admin password.
- **Environment variables:** `RELAY_ADMIN_PASSWORD` (12+ characters), `RELAY_BIND`, `RELAY_STATE`.

## Building

Run everything through `fork-build.bat`, and call it with a full path: `cmd //c "D:\\openagentd-fork\\fork-build.bat <command>"`.

`fork-build.bat` sets up:
- MSVC (vcvars64)
- Rust: `%USERPROFILE%\.cargo\bin`
- Bun: `D:\tools\bun-windows-x64`; the Tauri CLI runs as `bun x @tauri-apps/cli@2`
- Zig 0.17.0: `D:\DualGPU\kernel\tools-zig\...` (needed by libghostty-vt-sys)
- JDK 17: `D:\tools\jdk-17.0.21.1+2`
- Android SDK and NDK r29: `%LOCALAPPDATA%\Android\Sdk`
- Java temp-folder fixes: `D:/tmp-java`

Build scripts (gitignored, in the repo root):
- **`build-desktop.bat`:** builds `agentd`, copies it to `desktop/sidecar-bundle/bin`, then builds the MSI. Bump `version` in `desktop/src-tauri/tauri.conf.json` for every new MSI, or Windows won't upgrade.
- **Android release shrinking is off:** in the generated `mobile/src-tauri/gen/android/app/build.gradle.kts` (not committed), the release build type has `isMinifyEnabled = false` and `optimization { enable = false }`, because R8 made the app crash when Scan QR code opened the camera. Do this again after every `android init`.
- **`build-apk.bat`:** builds the aarch64 APK with `--config fork-windows-build.json`. Sign it by hand with `zipalign` and `apksigner.bat` (build-tools 36.0.0) and `%USERPROFILE%\.android\debug.keystore`.
  - After `android init`, patch `gen/android/buildSrc/.../BuildTask.kt` to `listOf("x", "@tauri-apps/cli@2", ...)`.
- **Relay:** `cargo build --release` in `relay-server`.

Release files are in `D:\openagentd-fork\release\`: the MSIs (3.67.0 and 3.67.1) and `OpenAgentd-Fork_3.67.0_Android.apk`. The APK has the current tunnel address built in, and the box on the phone can change it.

## User preferences

- Pick sensible defaults without asking; be quick.
- The user often works from a phone (Remote Control, AnyDesk): keep messages short and plain, and send files with the file tool.
- Don't stop the user's own servers or apps (including the original OpenAgentd) without permission. Only processes this work started may be stopped.
- Keep tokens, keys and passwords private.
