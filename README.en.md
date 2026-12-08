# FileHop

[![Release](https://img.shields.io/github/v/release/dsaakaner/FileHop?label=release&color=6366f1)](https://github.com/dsaakaner/FileHop/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Platform: Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%2F11-0078D4)](https://github.com/dsaakaner/FileHop/releases)
[![Support](https://img.shields.io/badge/support-Boosty-f15f2c)](https://boosty.to/xdavid/donate)

[Русский](README.md) | **English**

FileHop is a desktop app for transferring files between a phone and a computer, and between two computers on the same local network. It is built with Tauri v2, axum, and SvelteKit. The HTTP server listens on port 7431, and device discovery uses UDP 7433. Traffic goes over the local HTTP network without encryption, so the app is intended for trusted networks.

## Features

- Receive files from a device through a QR code or link.
- Select multiple files on the mobile page: per-file status and an overall result.
- Cancel an upload from the mobile page: if the server has already accepted the file, the client shows it as sent rather than cancelled.
- Send one or more files to a device through a QR code or link: each file has its own link and token.
- Transfer files between computers with explicit receiver confirmation (accept, decline, or timeout), progress, and cancellation.
- Synchronize clipboard text between devices and computers only after explicit opt-in, and only on a trusted network.
- Show a close dialog when incoming files are unsaved or confirmations are pending: Save, Do not save, Cancel.

## Interface

- Devices: discovered devices on the network and file sending.
- QR code: receive files from a device and send one or more files to a device through a QR code or link; the send queue keeps a separate link for each file.
- Clipboard: a separate tab for enabling synchronization, the trusted-network warning, text input, target device selection, history with copy and clear actions, and incoming text requests from other computers.
- Settings: UI theme and manual IP address. Clipboard controls live in the Clipboard tab; Settings keeps only an "Open clipboard" link.
- Clipboard actions on the desktop: "Save to clipboard" and "Send to device...". On the mobile page: "Send to clipboard" and "Get from clipboard". The send button stays disabled until a target device is selected.
- Clipboard statuses: "Text saved to clipboard", "Text sent to device", "Text received from clipboard", "Text copied".

## Network profile

| Channel | Protocol/port | Purpose |
|---|---:|---|
| HTTP | TCP 7431 | Mobile page, upload/download, status, clipboard |
| Discovery | UDP 7433 | Beacon-based device discovery on the local network |

Firewall: on first launch FileHop creates the inbound rules `FileHop TCP 7431` and `FileHop UDP 7433`. They are scoped to the executable, allow only those two ports, and are enabled for both the Private and Public profiles. Later launches update the existing rules instead of creating duplicates. Creating rules requires administrator rights; without them the app does not crash and shows the rule state plus ready-to-paste commands.

Discovery sends a beacon from every suitable LAN interface to that subnet's directed broadcast address (for example `192.168.0.255`); `255.255.255.255` is only a fallback. VPN and virtual adapters (Radmin, WARP, Tailscale, Hyper-V, VirtualBox, WSL and similar) are excluded even when their metric is lower. `192.168/16`, `10/8` and `172.16/12` are treated as LAN ranges; APIPA `169.254/16` and loopback are rejected.

The Windows Public network profile does not block FileHop by itself: firewall rules and client isolation are what matter. Guest, campus and corporate Wi-Fi networks often enable client isolation, so devices cannot see each other. In that case use a wired network or a different access point. The manual IP field sets the address published in the QR code and beacon when automatic selection picks a VPN adapter, but it does not bypass client isolation.

## Transfer behavior and limits

### Receiving files from a device

- Unsaved incoming files are queued and stored in the app's temporary directory until the user explicitly saves or declines them.
- Incoming queue limits: at most **32 items**, **4 GiB** of managed temporary storage in total, and a **30-minute** item TTL.
- When the item count or total size limit is exceeded, the server returns `507`; an oversized request body returns `413`; rate limiting returns `429`; a missing or invalid access code returns `401/403`.
- The mobile page shows clear messages for `413/507/429/401/403`.
- FileHop uses managed temporary prefixes (`up_`, `pc_`, `dl_`, `pcstage_`) and cleans them up on success, decline, timeout, a multipart read error after a file has already been accepted, or TTL expiry.

### Sending files to a device

- Multi-select and drag-and-drop: each selected file is appended to the local queue instead of replacing it.
- Each file gets its own download token and link; `GET /download?token=...` still returns one file as a stream.
- Queue item states: "Waiting for preparation", "Ready for download on device", "Downloaded", "Expired".
- The QR code and link show the selected item; the link can be copied for any ready item.
- "Remove" deletes the item from the queue and revokes its token without affecting other links.
- Download token lifetime is **10 minutes**; expired tokens are removed by TTL.
- Single-file selection works as before: one queue entry and one link.

### Computer-to-computer transfer

- Before a transfer starts, the receiver sees a request with the file name, size, and sender IP address.
- Large files beyond the pre-consent staging limit are not written to the receiver's disk beyond the limited staging buffer until the receiver explicitly accepts.
- On decline, timeout, or a staging/temp error, temporary data is cleaned up.
- The sender receives an explicit decline or error instead of waiting indefinitely.

### Close dialog

- If there are unsaved incoming files, pending computer-to-computer confirmations, or pending clipboard text confirmations, the app shows a close dialog.
- Actions: Save, Do not save, Cancel.
- While the close dialog is open, the UI acknowledges activity every 2 seconds. The safety fallback timer (7 seconds without an acknowledgement) fires only if the UI actually stops responding.
- Any user action in the dialog extends the wait. While a native save dialog is open or a file save is in progress, the fallback timer is suspended and cannot close the app or delete files.
- Cancel fully cancels the current fallback timer: the app will not close itself or delete files afterwards.
- Do not save declines unsaved incoming files and pending PC/clipboard requests with an explicit refusal to the sender.

### Clipboard

- Controls live in a separate Clipboard tab; Settings keeps only an "Open clipboard" link.
- Disabled by default. It is enabled only by an explicit user action.
- Text only, local network only, no encryption. Enable it only on a trusted network.
- The body limit for `/clipboard/push` and `/clipboard/pc` is **128 KiB**; larger bodies are rejected with `413` before full processing.
- `GET /clipboard/pull` works without a request body.
- Clipboard history is memory-only: at most 30 items, preview up to 120 characters.
- Duplicate text deduplication window: 120 seconds.
- Pull model is stateless: the receiver requests the text itself; automatic push delivery to a device is not used.

## Compatibility and security

- Clients and senders older than protocol v2 that do not provide the required v2 headers where mandatory receive an explicit `426` response.
- Threat model: the app is intended for a trusted local network. HTTP without TLS, unauthenticated discovery beacons, and an access code that protects against accidental connections but does not replace encryption or authentication.
- QR codes and links contain the address and access code; do not publish them in an untrusted environment.

## Support the project

FileHop is released under the MIT license. If the app is useful, you can support the developer voluntarily on Boosty:

- [Boosty](https://boosty.to/xdavid/donate)

Support does not affect app functionality, does not enable hidden telemetry, and does not change the threat model.

## Requirements for development

- Node.js and npm
- Rust (stable), minimum supported version: **1.90** (edition 2024)
- Tauri CLI / Tauri system dependencies for your OS

## Running

```bash
npm install
npm run tauri dev
```

Checks:

```bash
cargo fmt --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npm run check
```

## Version note

The app version is defined in `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`. Bump the version before tagging and building a release.
