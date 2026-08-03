# WorkScanner Desktop

Mac importer for [WorkScanner](https://github.com/liorwn/workscanner) — bring **iMessage**, **WhatsApp**, and **Telegram** conversations into your WorkScanner scans. Everything uploads to **your** WorkScanner server, nowhere else.

Built with Tauri 2 (Rust) + React.

## What it does

- **iMessage** — reads your local `~/Library/Messages/chat.db` directly (safe-copy + read-only open, so it never interferes with Messages.app). Requires Full Disk Access.
- **WhatsApp** — reads WhatsApp Desktop's local `ChatStorage.sqlite`, or parses exported `.txt` chat files.
- **Telegram** — parses the `result.json` produced by Telegram Desktop's "Export Telegram Data".
- **Voice messages** — extracts Apple's on-device Siri transcription (`IMAudioTranscription`) already embedded in iMessage audio messages. No audio is uploaded and nothing is sent to a transcription service.

## Privacy posture (read this)

- The app parses chat databases **on your Mac** and uploads only the parsed message records (sender, participants, timestamps, message text, and voice transcripts where Apple already produced one) to the WorkScanner server URL **you configure**.
- Raw database files, attachments, media, and audio never leave your machine.
- There is no telemetry, no third-party service, and no vendor cloud. If you self-host WorkScanner, your data goes only to your own deployment.
- Group-size filters let you skip large group chats; only chats you participated in are imported for iMessage.
- The API key is stored at `~/.config/workscanner/config.json` with `0600` permissions (owner-readable only). The macOS Keychain is deliberately not used — Keychain ACLs break on every unsigned binary update.
- iMessage import requires granting the app **Full Disk Access** (System Settings → Privacy & Security → Full Disk Access). That is macOS's mechanism for reading `chat.db`; the app uses it only for that.

## Install

1. Download the latest `.dmg` (or zipped `.app`) from [Releases](https://github.com/liorwn/workscanner-desktop/releases/latest).
2. Drag **WorkScanner** to Applications.
3. **The build is unsigned** (Apple Silicon, no notarization yet): on first launch, right-click the app → **Open** → **Open**. If macOS still refuses, run:
   ```bash
   xattr -dr com.apple.quarantine /Applications/WorkScanner.app
   ```

## Configure

1. Start (or deploy) your WorkScanner server. The app defaults to `http://localhost:3000`; change the **server url** field to your deployment's URL.
2. In WorkScanner, open **`/settings/bridge`** and create an API key (format `wsk_bridge_…` — shown once).
3. Paste the key into the app's welcome screen and connect.
4. Pick a source tab (iMessage / WhatsApp / Telegram), set the date range and group-size limit, and import. Imported messages appear in your next WorkScanner scan.

### iMessage: Full Disk Access

The app checks FDA and deep-links you to the right System Settings pane. On macOS Sequoia, grant FDA to the app binary itself (the FDA screen shows the exact path to add), then re-check.

## Build from source

Requires Rust (stable) and Node 20+.

```bash
npm install
npm run tauri build
```

The bundle lands in `src-tauri/target/release/bundle/`. For development:

```bash
npm run tauri dev
```

## Status

v0.1.0 — Apple Silicon only, unsigned. Signing/notarization is planned but not done; the README and release notes will say so plainly when that changes.

## License

[MIT](LICENSE)
