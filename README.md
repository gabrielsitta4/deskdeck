# deskdeck

[![Rust](https://img.shields.io/badge/Rust-agent%20and%20page-b7410e?style=for-the-badge)](https://www.rust-lang.org/)
[![Leptos](https://img.shields.io/badge/Leptos-0.8-ef3939?style=for-the-badge)](https://leptos.dev/)
[![Android](https://img.shields.io/badge/Android-9%2B-3ddc84?style=for-the-badge)](https://developer.android.com/)
[![License](https://img.shields.io/badge/license-GPL--3.0-green?style=for-the-badge)](LICENSE)

A desk panel for an Android phone that sits next to a Linux PC. The phone shows a deck of buttons that run commands on the PC, the media that is playing, the sound output and volume, open Claude Code sessions and the weather. After two minutes without a touch it switches to a rest screen with the clock and the latest desktop notifications from Omarchy; swiping one away also closes it on the PC. Held upright, as on an iPhone opened from Safari, the page switches to a portrait layout. When the PC shuts down or sleeps the phone locks itself, and it turns back on when the PC returns.

## Parts

- `agent/`: Rust server (axum) that runs on the PC. It serves the page, runs the buttons and streams the PC state.
- `web/`: the page, written with Leptos and built with Trunk.
- `android/`: a small Java app that opens the page full screen, plays the notice sound, reports the battery and locks or wakes the phone.
- `tools/`: a checker that keeps the CSS on the design tokens.

Session cards read the records in `~/.claude/state/sessions` and the weekly usage in `~/.cache/claude-statusline/usage.json`. Those files come from the author's own Claude Code hooks, so without them that part stays empty.

## Requirements

- Linux with PipeWire (`wpctl` and `pactl`)
- Rust and [Trunk](https://trunkrs.dev/)
- For the phone app: a JDK and the Android SDK with `build-tools/android-13` and `platforms/android-13` (default path `~/Android/Sdk`, or set `ANDROID_SDK`)

## Setup

1. Copy the example config and edit it:

   ```sh
   mkdir -p ~/.config/deskdeck
   cp deck.example.toml ~/.config/deskdeck/deck.toml
   ```

   Set `key` to a long random string and `www` to the full path of `web/dist`, then change the buttons to your own. Sound outputs take the sink names from `pactl list short sinks`. The example buttons use commands from the Omarchy desktop.

2. Build the page and the agent, then start the agent:

   ```sh
   (cd web && trunk build --release)
   cd agent && cargo build --release && ./target/release/deskdeck
   ```

3. In another terminal at the repo root, build the phone app with the PC address and install it:

   ```sh
   cd android
   ./scripts/build.sh 192.168.1.20
   adb install -r dist/deskdeck-v1.apk
   adb shell appops set com.deskdeck.panel SYSTEM_ALERT_WINDOW allow
   adb shell dpm set-active-admin com.deskdeck.panel/.AdminReceiver
   ```

   The key and port from the config are built into the app. The first build creates a signing key in `~/.config/deskdeck/android`; keep a copy of it, since updates need the same key. The `appops` line lets the app open on boot, and the `dpm` line lets it lock the phone while the PC is away. To uninstall later, turn off deskdeck under device admin apps in the phone settings first.

The agent has no protection other than the key, so run it only on your home network.

## Checks

```sh
(cd agent && cargo test)
(cd tools && cargo run --bin css)
```
