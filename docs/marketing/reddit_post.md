# Посты для Reddit

Базовый текст и адаптации под четыре сабреддита. Перед публикацией проверьте актуальные правила каждого сообщества: требования к карме, возраст аккаунта, формат self-promotion и допустимость ссылок.

## Базовый пост

### Варианты заголовка

- FileHop: local file and clipboard transfer for Windows without cloud or accounts
- I built a local-network file transfer app for Windows, feedback welcome
- FileHop – send files between phone and PC without uploading them to a cloud

### Текст

I am the developer of FileHop, a Windows app for moving files and clipboard text between devices on the same local network.

The problem I wanted to solve is small but annoying: sending a few files from a phone to a PC usually means a messenger that compresses media, a cloud drive that uploads everything to someone else's server, or a USB drive. FileHop keeps the transfer local.

How it works:

- The desktop app runs an HTTP server and shows a QR code or link.
- A phone opens a mobile page in the browser and sends one or more files to the PC.
- For PC-to-phone transfers, each queued file gets its own link and token.
- Two computers can discover each other over UDP broadcast and transfer files after the receiver explicitly accepts.
- Clipboard text synchronization is available as a separate, opt-in feature.

The app is built with Tauri v2, axum, and SvelteKit. It is open source under the MIT license.

Important limitations:

- Windows 10/11 only for now.
- Traffic uses HTTP without TLS. It is designed for a trusted local network, not for exposure to the internet.
- The access code prevents accidental connections; it is not encryption or full authentication.
- There is no telemetry and no cloud account.
- UDP broadcast discovery may be blocked by some networks; manual IP entry is available.
- Clipboard sync is off by default and sends text over plain HTTP when enabled.

Links:

- Source: https://github.com/dsaakaner/FileHop
- Release: https://github.com/dsaakaner/FileHop/releases/tag/v0.2.2

I am looking for feedback on the workflow, the limits, and the security model. I am happy to answer questions.

## r/selfhosted

### Заголовок

FileHop – local-network file and clipboard transfer for Windows (no cloud)

### Текст

I am the developer of FileHop. It is not a self-hosted server platform, so I want to be upfront: it is a small Windows desktop app that runs an HTTP server on the local machine and lets a phone or another PC transfer files over the LAN.

What it does:

- Phone-to-PC upload through a browser and QR code.
- PC-to-phone download queue with a separate token per file.
- PC-to-PC transfer with receiver confirmation.
- Opt-in clipboard text sync.
- No cloud, no account, no telemetry.

The stack is Tauri v2, axum, and SvelteKit. The HTTP server uses TCP 7431 and discovery uses UDP 7433. Incoming files are staged in a temporary directory with a 32-item queue, a 4 GiB cap, and a 30-minute TTL.

Security: HTTP without TLS, trusted LAN only. The access code is not encryption. Discovery is unauthenticated. Do not expose it to the internet.

If this is outside the scope of the subreddit, I understand. I am mainly interested in feedback from people who move files between their own devices.

Links: https://github.com/dsaakaner/FileHop

## r/privacy

### Заголовок

FileHop: local file transfer for Windows with no cloud and no telemetry

### Текст

I built FileHop because I wanted a simple way to move files between my phone and PC without uploading them to a third-party service.

The app runs a local HTTP server on the Windows machine. A phone opens a page in the browser and sends files directly over the LAN. Two PCs can transfer files after the receiver confirms. Clipboard text sync is optional and disabled by default.

Privacy properties:

- No cloud service and no account.
- No telemetry.
- Files are transferred between devices on the local network.
- Clipboard history is kept in memory only.
- The source code is available under MIT.

Limits and caveats:

- HTTP without TLS. This is not a replacement for encryption or a VPN.
- The access code protects against accidental connections, not a targeted attacker.
- The app is intended for a trusted local network.
- Windows 10/11 only.
- Discovery uses unauthenticated UDP broadcast.

I would rather describe the limits clearly than call it "secure". Feedback on the threat model is welcome.

Links: https://github.com/dsaakaner/FileHop

## r/software

### Заголовок

FileHop – file and clipboard transfer between Windows devices on a local network

### Текст

FileHop is a Windows app for local file transfer. It covers three scenarios:

- Phone to PC: open a QR code, select files in the browser, send.
- PC to phone: queue one or more files, each with its own link and 10-minute token.
- PC to PC: discover another computer, send a file, wait for the receiver to accept.

There is also an opt-in clipboard tab for text. It is off by default, keeps history in memory only, and has limits: 30 items, 512 KiB total, 20 sends per minute, and 120-second deduplication.

The app is built with Tauri v2, axum, and SvelteKit. It does not require an account or a cloud service. License: MIT.

Caveats: Windows only, HTTP without TLS, trusted LAN only, no telemetry. Discovery may not work in networks that block UDP broadcast; manual IP entry is available. FileHop creates inbound firewall rules for TCP 7431 and UDP 7433 on first launch when it has administrator rights. The Windows Public profile is not disqualifying, but guest, campus and corporate Wi-Fi often use client isolation, and manual IP does not bypass it.

Links:

- Source: https://github.com/dsaakaner/FileHop
- Release: https://github.com/dsaakaner/FileHop/releases/tag/v0.2.2

## r/windows

### Заголовок

FileHop – send files between your phone and Windows PC over the local network

### Текст

I made a small Windows app for a common task: moving files between a phone and a PC without using a cloud drive or a messenger.

FileHop runs on Windows 10/11. The desktop app shows a QR code, the phone opens a browser page, and the files go over the local network. In the other direction, you can queue several files on the PC and download each one from the phone through a separate link.

There is also PC-to-PC transfer with a confirmation prompt on the receiving side, and an optional clipboard text tab.

Things to know before trying it:

- It is not a cloud sync tool. It transfers files and does not keep a remote copy.
- Traffic is HTTP without TLS and is meant for a trusted home or office network.
- The app is open source under MIT.
- No account and no telemetry.
- Windows 10/11 only for now.

Links:

- Source: https://github.com/dsaakaner/FileHop
- Release: https://github.com/dsaakaner/FileHop/releases/tag/v0.2.2

## Правила публикации

- Указывать, что вы разработчик, в первых строках.
- Не публиковать один и тот же текст во все сабреддиты в один день.
- Проверить правила сабреддита по self-promotion и ссылкам.
- Не просить голоса, не использовать несколько аккаунтов, не голосовать за свои посты с других аккаунтов.
- Отвечать на вопросы о безопасности без защиты и оправданий.
- Не спорить с модераторами, если пост удалили.
- Не публиковать в r/selfhosted, если правила прямо запрещают desktop-утилиты, не являющиеся сервисами.
- Для r/privacy не использовать слова «анонимный» и «безопасный» без оговорок.
