# OpenAgentd Fork

A private fork of [lthoangg/openagentd](https://github.com/lthoangg/openagentd) v3.67.0 (Apache-2.0). Three changes:

1. You approve edits before they happen. Choose a mode in **Settings → Blocked files → Approvals**:
   - **Ask**: every file edit and shell command waits for Apply.
   - **Partial**: file edits run straight away (Undo still works). Shell commands that change things wait for Apply; read-only commands run.
   - **Auto**: nothing asks (the original behaviour).
2. Project folder lock. When it's on (the default), file tools and shell paths outside the project folder are refused.
3. Your own relay instead of the official cloud. There is no Google sign-in: a small server on your PC approves devices with your own password. A Cloudflare tunnel makes it reachable from anywhere.

The app is named **OpenAgentd Fork** and has its own app ID and its own folders:

- `~/.config/openagentd-fork`
- `~/.local/share/openagentd-fork`
- `~/.local/state/openagentd-fork`
- `~/.cache/openagentd-fork`

So it installs and runs next to the original without sharing chats, settings or sign-in. The upstream auto-updater feed is removed, so the original's updates can never replace it.

## Files

| What | Where |
|---|---|
| Approval modes | `appv3/crates/agent/src/approval.rs`, hooked into `confirm.rs` and `agent/dispatch.rs` |
| Policy file (`fork.yaml`: `approvals`, `folder_lock`) | `appv3/crates/core/src/fork_policy.rs` |
| Folder lock | `appv3/crates/tools/src/denied.rs` (`outside_project`) |
| Settings API | `GET/PUT /settings/fork-policy` in `appv3/crates/api/src/routes/settings.rs` |
| Settings UI | `web/src/components/settings/ForkPolicySection.tsx` |
| Relay address at runtime | `native/cloud/src/endpoints.rs` (`relay-url.txt`). Desktop: `~/.config/openagentd-fork/relay-url.txt`. Phone: the box on the sign-in screen. |
| Relay server | `relay-server/` (device sign-in, accounts, relay WebSockets; based on the upstream test cloud) |

## Relay

The relay files are in `D:\openagentd-relay`: `openagentd-relay.exe`, `cloudflared.exe`, `admin-password.txt` (keep this private) and `START-RELAY.bat`.

1. Run `START-RELAY.bat`. It starts the relay on `127.0.0.1:8787` and a Cloudflare quick tunnel to it, prints the public `https://….trycloudflare.com` address, saves it to `relay-url.txt`, and copies it to the clipboard.
2. Paste that address into the desktop app (Settings → Blocked files → Relay address) and into the phone's sign-in screen (Relay address → Save).
3. Sign in. The device shows a code. Open `<relay address>/device`, enter the code and the admin password, and tap Approve. The first approval creates your single account.
4. Every device after the first joins on its own: the desktop app approves it automatically (no Review, no code to compare), because the relay sign-in already checked the admin password. The desktop app must be running. To turn this off, put `auto_approve: false` in `~/.config/openagentd-fork/fork.yaml`.

A quick tunnel's address changes every time it restarts. For a fixed address, create a free Cloudflare account, add a domain, and run a named tunnel (`cloudflared tunnel login`, `cloudflared tunnel create relay`, `cloudflared tunnel route dns relay relay.yourdomain.com`). Then use `https://relay.yourdomain.com` once and never change it again.

Relay state (accounts, devices) is saved in `relay-state.json`.

## Build

Run commands through `fork-build.bat`, which puts MSVC, Rust, Bun, JDK 17, the Android SDK/NDK and Zig on PATH.

- Desktop MSI: build the sidecar with `cargo build --profile release -p appv3-cli` in `appv3`, copy `agentd.exe` to `desktop/sidecar-bundle/bin/`, then run `bun x @tauri-apps/cli@2 build --bundles msi` in `desktop/src-tauri`.
- Android APK: run `bun x @tauri-apps/cli@2 android build --apk --target aarch64` in `mobile/src-tauri`, then sign it with the debug key (`zipalign` + `apksigner`). On Windows, use `--config fork-windows-build.json` (it skips `make`), and after `android init`, change `listOf("tauri", ...)` in `gen/android/buildSrc/.../BuildTask.kt` to `listOf("x", "@tauri-apps/cli@2", ...)`.
- Relay: `cargo build --release` in `relay-server`.

`FORK_CLOUD_API=<url>` at build time changes the default relay address. `relay-url.txt` overrides it at runtime.

## Not changed

- The connector gallery and the MCP OAuth callback page still point at upstream hosts.
- Push notifications go through the official push service only. The self-hosted relay accepts push registrations and drops them.
