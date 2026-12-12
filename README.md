# Rafiq

**Rafiq is an AI agent app for Windows and Android that runs on your own local models.** It plans, reads and edits files, runs commands and shows every step, with the model on your own PC instead of a cloud service. The phone app connects to the PC from anywhere, and other apps can use the same model through an OpenAI-compatible API.

<p align="center">
  <a href="https://github.com/Abdelhayali/rafiq/releases/latest"><img src="https://img.shields.io/github/v/release/Abdelhayali/rafiq?label=release&color=5AA8E2" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache%202.0-3F3429" alt="Apache 2.0"></a>
</p>

<p align="center">
  <img src="documents/assets/rafiq/android-chat.jpg" alt="Rafiq on Android: an answer in Arabic and English from the local Qwen4 model" width="300">
</p>

## Download

From the [latest release](https://github.com/Abdelhayali/rafiq/releases/latest):

- **Windows:** `Rafiq_X_x64.msi`
- **Android:** `Rafiq_X_Android.apk` (arm64)

Both apps update themselves: when a new release is published here, Rafiq downloads it and asks you to restart (Windows) or to install (Android). Updates are signed, and the app installs only signed ones.

## What it does

- **Agent on your own PC:** chats, files, terminal, project folder lock, and edit approvals before changes land.
- **Local models, with a built-in launcher:** the [DualGPU launcher](https://github.com/Abdelhayali/DualGPU-V100-A4500) ships inside Rafiq and starts the model. Models stay in their own folder, and a new PC downloads them on first use.
- **Phone app:** scan the QR code once, then use the PC's agent and model from anywhere.
- **Fixed address:** Rafiq keeps one address that stays the same after restarts. A free Cloudflare Worker forwards it to the PC's current tunnel.
- **OpenAI-compatible API:** **Settings > Model API** shows the URL (ending in `/llm/v1`) and the key, for any app that speaks the OpenAI API.
- **Arabic and English:** each paragraph, list and table cell follows the direction of its own text.
- **Memory that updates itself:** after each reply it keeps short notes about you and your project (turn off with `memory_update: false` in `fork.yaml`).

## The model launcher

<img src="documents/assets/rafiq/launcher.webp" alt="DualGPU launcher: model, preset, engine, files and live GPU use">

Measured on a Tesla V100 16 GB and an RTX A4500 20 GB with Qwen4-35B-A3B (GSQ IQ3_XXS), 1M context, pictures on:

| Setup | Benchmark | Writing speed |
|---|---|---|
| V100 alone, Strata + DFlash2 | 96.1 (coding 93.8) | 95–194 tok/s, 178 average |
| A4500, Strata + MTP | 94.9 (coding 93.8) | 156–242 tok/s, 208 average |

Full results and configs are in the [DualGPU repository](https://github.com/Abdelhayali/DualGPU-V100-A4500).

## Using the API

```bash
curl https://<your-fixed-address>/llm/v1/chat/completions \
  -H "Authorization: Bearer <key from Settings > Model API>" \
  -H "Content-Type: application/json" \
  -d '{"model":"local","messages":[{"role":"user","content":"Hello"}]}'
```

Any model name works; the PC answers with the model that is loaded.

## Building

- **Windows:** `fork-build.bat build-desktop.bat` writes the MSI and its update signature. The signing key stays outside the repo.
- **Android:** `fork-build.bat build-apk.bat`.
- **Release:** `tools/publish-release.sh <version> <notes.md>` uploads the MSI, the APK and the two update feeds (`latest.json`, `latest-android.json`).

## License and credit

Rafiq is based on [lthoangg/openagentd](https://github.com/lthoangg/openagentd) and keeps its [Apache License 2.0](LICENSE) and [NOTICE](NOTICE). You may use, change and share it under that license; changed files carry notes on what changed.
