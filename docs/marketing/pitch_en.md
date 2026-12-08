# FileHop — local file and clipboard transfer for Windows

## Subtitle

Move files between a phone and a Windows PC, or between two PCs on the same local network. No cloud, no accounts, no internet connection required.

## The problem

Sending a file from a phone to a computer should be simple. In practice, people choose between messengers that compress photos and videos, cloud drives that upload data to someone else's servers, email attachments with size limits, and USB drives that are easy to forget.

On a local network, the transfer can happen directly. But many existing tools focus on a single device type, require a server setup, or leave users guessing where their data goes.

FileHop was built for one narrow use case: move a file or a piece of text between devices you control without routing it through an external service.

## The solution

FileHop runs an HTTP server on the Windows PC and shows a QR code or link. A phone opens a mobile page in its browser, selects files, and sends them to the PC. In the other direction, the desktop app builds a queue of files, gives each file its own link and token, and lets the phone download what it needs.

Two computers running FileHop discover each other through a UDP broadcast. Before a transfer starts, the receiver sees the file name, size, and sender address and explicitly accepts or declines it. A separate tab handles clipboard text, which is disabled by default and must be enabled by the user.

There is no registration, no cloud dependency, and no telemetry. Data moves between the user's devices over the local network.

## Features

- Receive one or more files from a phone through a QR code or link.
- Per-file status and an overall result on the mobile page.
- Cancel an in-progress upload from the phone.
- Send one or more files from the PC to a phone, with a separate link and token for each file.
- Transfer files between computers with receiver confirmation, progress, and cancellation.
- Synchronize clipboard text between devices after explicit opt-in.
- Keep clipboard history in memory: up to 30 items, with total size, rate, and duplicate limits.
- Show a close dialog when incoming files or pending confirmations are unsaved.
- Use light and dark themes with a single vertical scrollbar and no horizontal scrolling.

## How it works

FileHop is built with Tauri v2, axum, and SvelteKit. The HTTP server listens on TCP port 7431, and device discovery uses UDP port 7433. The mobile page runs in a regular browser, so no phone app is required.

Incoming files are staged in the application's temporary directory. The queue is limited to 32 items, 4 GiB of managed temporary storage, and a 30-minute TTL. Temporary files are removed after saving, declining, timeout, or a read error.

Computer-to-computer transfers use a separate protocol with explicit consent. Large files are not written to the receiver's disk beyond a limited staging buffer before the receiver accepts. Older clients that do not support the current protocol receive an explicit 426 Upgrade Required response.

## Security model and limitations

FileHop is designed for a trusted local network. Traffic uses HTTP without TLS. The access code protects against accidental connections; it does not replace encryption or full authentication. QR codes and links contain the address and access code, so they should not be shared in an untrusted environment.

Discovery relies on UDP broadcast and may be blocked by some networks. FileHop creates inbound firewall rules for TCP 7431 and UDP 7433 on first launch when it has administrator rights; without them the app shows the rule state and manual commands. The Windows Public profile is not disqualifying, but guest, campus and corporate Wi-Fi often use client isolation. If automatic discovery fails, the IP address can be entered manually, though it does not bypass isolation. The desktop app currently runs on Windows 10/11, and the mobile side works in a browser. Clipboard synchronization is off by default; before enabling it, the app warns that text is sent over the local network without encryption.

There is no telemetry. FileHop does not send data to external servers and does not require a cloud account.

## Screenshots

Placeholders live in `docs/marketing/assets/screenshots/`:

1. `01-devices-1600x1000.placeholder.svg` — devices on the local network.
2. `02-qr-receive-1600x1000.placeholder.svg` — receiving files from a phone.
3. `03-qr-send-queue-1600x1000.placeholder.svg` — the send queue.
4. `04-clipboard-1600x1000.placeholder.svg` — the clipboard tab.
5. `05-settings-support-1600x1000.placeholder.svg` — settings and the support block.
6. `06-close-dialog-1600x1000.placeholder.svg` — the unsaved-files close dialog.
7. `07-mobile-390x844.placeholder.svg` — the mobile page in a browser.

Before publication, replace the placeholders with real screenshots. Hide access codes, IP addresses, and device names in every frame.

## Links

- Release: https://github.com/dsaakaner/FileHop/releases/tag/v0.2.2
- Source code: https://github.com/dsaakaner/FileHop
- README in Russian: https://github.com/dsaakaner/FileHop/blob/main/README.md

## Support the project

FileHop is released under the MIT license. If the app is useful, you can support the developer voluntarily:

- Boosty: https://boosty.to/xdavid/donate

Support does not affect app functionality and does not enable hidden telemetry.
