# Show HN: FileHop

## Заголовок

Show HN: FileHop – local file and clipboard transfer for Windows

## Тип публикации

Текстовая публикация с ссылкой на репозиторий или релиз. В поле URL рекомендуется указать GitHub-репозиторий, а ссылку на релиз и установщик дать в тексте или первом комментарии.

## Основной текст

I built FileHop, a Windows app for moving files and clipboard text between devices on the same local network. It does not use a cloud service, does not require an account, and does not collect telemetry.

The workflow is simple. The desktop app runs an HTTP server and shows a QR code or link. A phone opens a mobile page in the browser, selects one or more files, and sends them to the PC. In the other direction, the desktop app builds a queue of files, gives each file its own link and token, and lets the phone download what it needs. Two computers running FileHop can discover each other over UDP broadcast and transfer files after the receiver explicitly accepts.

The app is built with Tauri v2, axum, and SvelteKit. The HTTP server listens on TCP 7431, and discovery uses UDP 7433. Incoming files are staged in a temporary directory with a 32-item queue, a 4 GiB managed-storage cap, and a 30-minute TTL. Download links expire after 10 minutes. Clipboard history stays in memory, is limited to 30 items, and is disabled by default.

Security model: FileHop is designed for a trusted local network. Traffic uses HTTP without TLS. The access code prevents accidental connections; it is not encryption or full authentication. Discovery is unauthenticated, so the app is not meant to be exposed to the public internet. Clipboard sync also sends text over plain HTTP and must be enabled explicitly.

Current limitations: Windows 10/11 only, no separate mobile app, and UDP broadcast may be blocked by some networks. FileHop creates inbound firewall rules for TCP 7431 and UDP 7433 on first launch when it has administrator rights; without them the app shows the rule state and manual commands. The Windows Public profile is not disqualifying by itself, but guest, campus and corporate Wi-Fi often enable client isolation. In that case a wired network helps, and the IP address can be entered manually, though manual IP does not bypass isolation. Older clients that do not support the current PC-to-PC protocol receive an explicit 426 Upgrade Required response.

The project is MIT-licensed. I would appreciate feedback on the UX, the security model, and the parts that are still rough.

Links:

- Source: https://github.com/dsaakaner/FileHop
- Release v0.2.2: https://github.com/dsaakaner/FileHop/releases/tag/v0.2.2
- README in English: https://github.com/dsaakaner/FileHop/blob/main/README.en.md

## Первый комментарий

A few implementation notes that may be useful:

- The desktop app is Tauri v2 with a Rust backend. The HTTP layer is axum, and the UI is SvelteKit.
- The mobile page is served by the desktop app. There is no phone app to install.
- PC-to-PC transfers use a separate protocol with receiver consent. Large files are not written to the receiver's disk beyond a limited staging buffer before acceptance.
- The close dialog has a watchdog for a hung UI, but it is paused while a native save dialog is open or a save is in progress.
- Clipboard synchronization is opt-in, memory-only, and rate-limited.

I am happy to answer questions about the architecture, the threat model, or the limits.

## Чек-лист перед публикацией

- Проверить, что заголовок не обещает шифрование, анонимность или безопасность.
- Убедиться, что ссылка на репозиторий открывается без авторизации.
- Проверить, что релиз v0.2.2 и MSI доступны.
- Не просить голоса и не использовать несколько аккаунтов.
- Быть готовым отвечать на критику по HTTP и модели угроз.
- Не публиковать в часы, когда нет возможности отвечать в течение нескольких часов.
- После публикации не редактировать заголовок без необходимости.
