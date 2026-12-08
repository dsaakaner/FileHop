# Готовые тексты для публикации

Файл содержит тексты для всех площадок запуска FileHop. Правила общие: без эмодзи, без обещаний шифрования, анонимности или «полной безопасности», с явной моделью угроз.

Профиль поддержки на Boosty называется «Давид Саакян». В текстах используется формулировка «поддержать разработчика» или «поддержать проект через профиль разработчика», а не «поддержать FileHop на Boosty».

## Общие ссылки

- Релиз: https://github.com/dsaakaner/FileHop/releases/latest
- Репозиторий: https://github.com/dsaakaner/FileHop
- Поддержка разработчика: https://boosty.to/xdavid/donate
- Лицензия: MIT

## Общие факты

- Windows 10/11, установщик MSI, WebView2.
- Tauri v2, Rust, axum, SvelteKit.
- HTTP-сервер на TCP 7431, discovery на UDP 7433.
- Приём файлов с телефона по QR-коду или ссылке, без мобильного приложения.
- Передача между компьютерами с явным подтверждением получателя.
- Буфер обмена: только текст, выключен по умолчанию, хранится в памяти.
- Входящая очередь: 32 элемента, 4 ГиБ, TTL 30 минут.
- Download-токен: 10 минут.
- Буфер обмена: тело запроса 128 КиБ, история 30 элементов, дедупликация 120 секунд.
- Нет облака, аккаунта и телеметрии.
- HTTP без TLS, доверенная локальная сеть, код доступа не заменяет шифрование, discovery без аутентификации.

## Общий чек-лист

- [ ] Ссылка релиза открывается и ведёт на актуальную версию.
- [ ] Ссылка Boosty открывается и ведёт на профиль разработчика.
- [ ] В тексте нет эмодзи.
- [ ] Нет обещаний шифрования, анонимности или «полной безопасности».
- [ ] Модель угроз указана явно.
- [ ] Нет кода доступа, IP-адресов и имён устройств на скриншотах.
- [ ] Проверены длина, орфография и форматирование площадки.
- [ ] Соблюдены правила площадки о саморекламе.

---

## 1. Boosty

- Язык: русский.
- Формат: первый пост-анонс.
- Объём: 200–400 слов.
- Рекомендуемое время: вторник, 10:00 UTC (13:00 МСК).
- Теги: FileHop, open source, Tauri, Rust, локальная сеть, передача файлов.
- Ссылки: релиз, репозиторий, профиль разработчика.
- Категория: разработка, open source.

### Текст

# FileHop — передача файлов в локальной сети

FileHop — приложение для Windows 10 и 11, которое передаёт файлы между телефоном и компьютером, а также между двумя компьютерами в одной локальной сети. Облако, аккаунт и телеметрия не используются.

Сценарий простой. На компьютере открывается QR-код. Телефон сканирует его, открывает страницу в браузере и отправляет файлы. Отдельное приложение на телефон не нужно. Для передачи между компьютерами получатель видит имя файла, размер и адрес отправителя и явно подтверждает приём.

Что уже умеет FileHop:

- приём файлов с телефона по QR-коду или ссылке, в том числе нескольких файлов сразу;
- отправка файлов с компьютера на телефон через очередь со ссылкой и токеном на каждый файл;
- передача между компьютерами с подтверждением, прогрессом и отменой;
- буфер обмена для текста, только по явному включению;
- диалог закрытия при несохранённых файлах.

Приложение собрано на Tauri v2: Rust, axum и SvelteKit. HTTP-сервер работает на TCP-порту 7431, обнаружение устройств — по UDP 7433. Установщик MSI рассчитан на Windows 10/11 и WebView2.

Важно про безопасность: FileHop работает в доверенной локальной сети по HTTP без TLS. Код доступа защищает от случайного подключения, но не заменяет шифрование. Discovery-запросы не аутентифицированы, поэтому приложение не стоит выставлять в интернет. Буфер обмена по умолчанию выключен.

Релиз и исходный код:

- https://github.com/dsaakaner/FileHop/releases/latest
- https://github.com/dsaakaner/FileHop

Лицензия MIT.

Если хотите поддержать разработчика, это можно сделать через профиль «Давид Саакян» на Boosty: https://boosty.to/xdavid/donate. Поддержка добровольная и не влияет на функции приложения.

### Чек-лист

- [ ] Пост опубликован от профиля «Давид Саакян», а не от имени FileHop.
- [ ] Проверена ссылка на релиз.
- [ ] Проверена ссылка на Boosty.
- [ ] Указана модель угроз.
- [ ] Нет эмодзи и маркетинговых преувеличений.
- [ ] Добавлены теги и обложка.

---

## 2. Product Hunt

- Язык: английский.
- Формат: tagline, description, первый комментарий создателя.
- Объём: tagline 8–12 слов, description до 60 слов, комментарий 300–500 слов.
- Рекомендуемое время: вторник, 08:01 UTC (00:01 по тихоокеанскому времени).
- Теги: Developer Tools, Productivity, File Sharing, Open Source, Privacy, Windows.
- Ссылки: релиз, репозиторий, профиль разработчика.
- Категория: Developer Tools, Productivity.

### Tagline

Transfer files between devices on your local network without the cloud.

### Description

FileHop is a Windows app for sending files between a phone and a PC, or between two PCs, over the local network. Scan a QR code, open the page in a browser, and send files without an account, cloud storage, or telemetry. Built with Tauri, Rust, and SvelteKit. MIT licensed.

### Первый комментарий

Hi Product Hunt,

I built FileHop because the simple task of moving a file from my phone to my PC kept turning into a choice between cloud uploads, compressed photos in messengers, and USB cables.

FileHop is a Windows app that runs a small HTTP server on the local network. You open a QR code on the PC, scan it with your phone, and a browser page opens. From there you can send one or several files to the computer. No mobile app, no account, no cloud storage.

The app also handles the reverse direction: a send queue with a separate link and token for each file, so you can move files from the PC to the phone. The token expires after 10 minutes. Between two computers, the receiver sees the file name, size, and sender address and must explicitly accept the transfer.

A few details:

- multi-file upload from the phone with per-file status and cancellation;
- PC-to-PC transfers with consent, progress, and cancel;
- clipboard sync for text, off by default and memory-only;
- a close dialog when incoming files are unsaved.

The stack is Tauri v2, Rust, axum, and SvelteKit. The HTTP server listens on TCP 7431 and discovery uses UDP 7433. The MSI targets Windows 10/11 with WebView2.

The security model is deliberately boring and honest. FileHop is designed for a trusted local network. Traffic is HTTP without TLS. The access code prevents accidental connections; it is not encryption. Discovery is unauthenticated, so the app should not be exposed to the public internet. Clipboard sync is opt-in.

Limitations: Windows only for now, no separate mobile app, and some networks block UDP broadcast. FileHop creates inbound firewall rules for TCP 7431 and UDP 7433 on first launch when it has administrator rights; without them the app shows manual commands. The Windows Public profile is not disqualifying, but guest, campus and corporate Wi-Fi often use client isolation. In that case a wired network helps, and the manual IP field can fix the published address.

Release: https://github.com/dsaakaner/FileHop/releases/latest
Source: https://github.com/dsaakaner/FileHop

I would appreciate feedback on the onboarding, the transfer flow, and the places where the app is still rough.

If you want to support the developer, there is a Boosty profile: https://boosty.to/xdavid/donate

Thanks for reading.

### Чек-лист

- [ ] Запуск в 00:01 по тихоокеанскому времени, не позже.
- [ ] Загружены иконка, галерея и баннер 1270x760.
- [ ] Первый комментарий опубликован сразу после запуска.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.
- [ ] Создатель отвечает на комментарии в день запуска.

---

## 3. Hacker News (Show HN)

- Язык: английский.
- Формат: Show HN.
- Объём: 200–400 слов.
- Рекомендуемое время: вторник, 14:00 UTC (10:00 по восточному времени).
- Теги: Show HN.
- Ссылки: релиз, репозиторий, профиль разработчика.
- Категория: Show HN.

### Заголовок

Show HN: FileHop — transfer files in LAN without internet

### Текст

Hi HN,

FileHop is a Windows app for transferring files between a phone and a computer, or between two computers, on the same local network. It is built with Tauri v2, Rust, axum, and SvelteKit.

The problem I wanted to solve is small but persistent: moving a file from a phone to a PC usually means a cloud drive, a messenger that recompresses media, or a cable. None of these is ideal when both devices are already on the same network.

FileHop runs an HTTP server on TCP 7431. The PC shows a QR code; the phone opens a browser page and uploads files. There is no mobile app and no account. The reverse direction is a send queue with a separate link and 10-minute token per file. PC-to-PC transfers require explicit acceptance on the receiving side.

Other features: multi-file upload with per-file status, cancellation, clipboard sync for text (off by default, memory-only), and a close dialog for unsaved incoming files.

Security model: trusted local network only. HTTP without TLS. The access code reduces accidental connections but is not encryption. Discovery over UDP 7433 is unauthenticated. Clipboard sync is opt-in. I would not expose it to the internet.

Limitations: Windows 10/11 only, no mobile app, UDP broadcast may be blocked, and older clients get an explicit 426 Upgrade Required response. Firewall rules for TCP 7431 and UDP 7433 are created on first launch when the app has administrator rights. The Public profile is not disqualifying, but client isolation on guest or corporate Wi-Fi may require a wired network or manual IP.

The app is MIT licensed.

- Release: https://github.com/dsaakaner/FileHop/releases/latest
- Source: https://github.com/dsaakaner/FileHop

I am looking for feedback on the workflow, the security model, and the parts that still feel unfinished. If you want to support the developer: https://boosty.to/xdavid/donate

### Чек-лист

- [ ] Заголовок начинается с Show HN.
- [ ] Ссылка ведёт на релиз, а не на главную страницу.
- [ ] В тексте нет маркетинговых формулировок.
- [ ] Указана модель угроз и ограничения.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Создатель готов отвечать на технические вопросы.

---

## 4. Reddit

### 4.1. r/selfhosted

- Язык: английский.
- Объём: 200–400 слов.
- Рекомендуемое время: вторник, 15:00 UTC.
- Теги: Project, Self-hosted, LAN, Windows.
- Ссылки: релиз, репозиторий, профиль разработчика.

#### Заголовок

FileHop: LAN-only file transfer for Windows, no cloud or account

#### Текст

I built FileHop because I wanted a simple way to move files between my phone and my Windows PC without uploading them to a cloud drive or sending them through a messenger that recompresses photos.

FileHop runs a small HTTP server on the local network. The PC shows a QR code, the phone opens a browser page, and you can send one or several files. There is no mobile app, no account, and no telemetry. The app also has a send queue from PC to phone with a separate link and 10-minute token per file. Between two PCs, the receiver sees the file name, size, and sender address and has to accept the transfer.

A few implementation details: Tauri v2, Rust, axum, SvelteKit. HTTP on TCP 7431, discovery over UDP 7433. The MSI is for Windows 10/11 with WebView2. Incoming queue limits are 32 items, 4 GiB total, and a 30-minute TTL.

To be clear, FileHop is not a self-hosted service and not a Syncthing replacement. It is an ad-hoc LAN transfer utility. There is no Docker image, no always-on server, and no sync folder. I am posting it here because the local-first approach may be interesting to this community, not because it competes with the projects usually featured here.

Security model: trusted LAN only. HTTP without TLS. The access code is not encryption. Discovery is unauthenticated. Do not expose it to the internet. Clipboard sync is text-only and off by default.

Limitations: Windows only, no mobile app, UDP broadcast can be blocked by some networks, and older clients get 426. Firewall rules for TCP 7431 and UDP 7433 are created on first launch when the app has administrator rights. The Public profile is not disqualifying, but client isolation on guest and corporate Wi-Fi can prevent discovery; manual IP or a wired network is the fallback.

- Release: https://github.com/dsaakaner/FileHop/releases/latest
- Source: https://github.com/dsaakaner/FileHop

Feedback on the workflow and the LAN discovery would be useful. If you want to support the developer: https://boosty.to/xdavid/donate

#### Чек-лист

- [ ] Проверены правила сабреддита о проектах и саморекламе.
- [ ] Указано, что это не self-hosted сервис.
- [ ] Нет сравнения с конкурентами в уничижительном тоне.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.

### 4.2. r/privacy

- Язык: английский.
- Объём: 200–400 слов.
- Рекомендуемое время: среда, 15:00 UTC.
- Теги: Privacy, No Telemetry, Local Network.
- Ссылки: релиз, репозиторий, профиль разработчика.

#### Заголовок

I built a LAN file transfer app with no telemetry and no cloud account

#### Текст

FileHop is a Windows app for transferring files between a phone and a PC, or between two PCs, on the local network. I built it around a simple privacy property: the file goes from one device to another without a cloud account in the middle.

What the app does not do:

- it does not create an account;
- it does not upload files to a third-party service;
- it does not collect telemetry or analytics;
- it does not run a background sync service.

The phone opens a browser page served by the PC. The PC shows a QR code, and the phone sends files directly over the local network. Between two PCs, the receiver must explicitly accept the transfer. Clipboard sync is text-only, off by default, and memory-only.

External links, including the support page, open in the default browser only when the user clicks them.

The honest caveat: FileHop uses HTTP without TLS. It is designed for a trusted local network. The access code prevents accidental connections, but it is not encryption or full authentication. Discovery is unauthenticated, so the app should not be exposed to the public internet or used on an untrusted network.

Limitations: Windows 10/11 only, no mobile app, UDP broadcast may be blocked, and older clients get 426 Upgrade Required. Firewall rules for TCP 7431 and UDP 7433 are created on first launch when the app has administrator rights. The Public profile is not disqualifying, but guest and corporate Wi-Fi often use client isolation.

- Release: https://github.com/dsaakaner/FileHop/releases/latest
- Source: https://github.com/dsaakaner/FileHop

I would appreciate feedback on the privacy model and on what should be documented more clearly. If you want to support the developer: https://boosty.to/xdavid/donate

#### Чек-лист

- [ ] Проверены правила сабреддита о саморекламе.
- [ ] Явно указано, что трафик идёт по HTTP без TLS.
- [ ] Нет утверждений об анонимности.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.

### 4.3. r/software

- Язык: английский.
- Объём: 200–400 слов.
- Рекомендуемое время: четверг, 15:00 UTC.
- Теги: Software, Windows, File Transfer, Open Source.
- Ссылки: релиз, репозиторий, профиль разработчика.

#### Заголовок

FileHop: transfer files between phone and Windows PC over local network

#### Текст

There are many ways to move a file from a phone to a Windows PC. Cloud drives work, but they upload the file to a server first. Messengers are convenient, but they often recompress images and videos. AirDrop and Nearby Share are tied to specific platforms. LocalSend is a good cross-platform option. Syncthing is excellent for continuous sync, but it is a different model.

FileHop is my attempt at a small, focused tool for ad-hoc transfers on a local network. The PC runs an HTTP server, shows a QR code, and the phone opens a browser page. No mobile app is required. You can send one or several files and see the status of each one.

Features:

- multi-file upload from the phone, with per-file status and cancellation;
- PC-to-phone send queue with a separate link and 10-minute token per file;
- PC-to-PC transfers with explicit consent, progress, and cancel;
- clipboard sync for text, off by default and memory-only;
- close dialog for unsaved incoming files.

The stack is Tauri v2, Rust, axum, and SvelteKit. The MSI targets Windows 10/11 with WebView2. Incoming queue limits are 32 items, 4 GiB total, and a 30-minute TTL.

Tradeoffs: Windows only, no mobile app, and no TLS. FileHop is for trusted local networks. The access code is not encryption. Discovery is unauthenticated. If you need encryption or internet transfers, this is not the right tool.

- Release: https://github.com/dsaakaner/FileHop/releases/latest
- Source: https://github.com/dsaakaner/FileHop

Feedback on the feature set and the comparison with existing tools is welcome. If you want to support the developer: https://boosty.to/xdavid/donate

#### Чек-лист

- [ ] Сравнение с альтернативами корректное и без уничижительных формулировок.
- [ ] Указаны ограничения.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.
- [ ] Проверены правила сабреддита.

### 4.4. r/windows

- Язык: английский.
- Объём: 200–400 слов.
- Рекомендуемое время: суббота, 14:00 UTC.
- Теги: Windows 10, Windows 11, App, File Transfer.
- Ссылки: релиз, репозиторий, профиль разработчика.

#### Заголовок

FileHop: a small Windows app for local file transfers (MSI, Windows 10/11)

#### Текст

FileHop is a Windows 10/11 app for transferring files between a phone and a PC, or between two PCs, over the local network. It installs from a standard MSI and uses WebView2, which is already present on most updated Windows systems.

The workflow is simple. Open FileHop on the PC, show the QR code, scan it with your phone, and a browser page opens. From there you can send one or several files. There is no mobile app to install and no account to create.

The app also supports sending files from the PC to the phone through a queue. Each file gets its own link and a token that expires after 10 minutes. Between two PCs, the receiver sees the file name, size, and sender address and must accept the transfer.

Other features: multi-file upload with per-file status, cancellation, clipboard sync for text (off by default), and a close dialog for unsaved incoming files.

Firewall notes: FileHop creates inbound rules for TCP 7431 and UDP 7433 on first launch, scoped to its executable and enabled for both Private and Public profiles. Creating rules needs administrator rights; without them the app shows the rule state and manual commands. The Public profile is not disqualifying by itself. Guest, campus and corporate Wi-Fi often use client isolation, so devices cannot see each other; a wired network or another access point helps. The manual IP field fixes the address published in the QR code and beacon when a VPN adapter is chosen automatically, but it does not bypass client isolation.

The security model is honest: HTTP without TLS, trusted local network only. The access code is not encryption. Discovery is unauthenticated. Do not expose the app to the internet.

Limitations: Windows only, no mobile app, some networks block UDP broadcast, guest and corporate Wi-Fi may use client isolation, and older clients get 426 Upgrade Required.

- Release: https://github.com/dsaakaner/FileHop/releases/latest
- Source: https://github.com/dsaakaner/FileHop

If you try it, I would appreciate feedback on installation and the first-run experience. If you want to support the developer: https://boosty.to/xdavid/donate

#### Чек-лист

- [ ] Указаны требования Windows 10/11 и WebView2.
- [ ] Указаны порты и настройка брандмауэра.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.
- [ ] Проверены правила сабреддита.

---

## 5. Telegram

### 5.1. Короткий вариант

- Язык: русский.
- Объём: 50–100 слов.
- Рекомендуемое время: среда, 09:00 UTC (12:00 МСК).
- Теги: #opensource #filesharing #windows.
- Ссылки: релиз.
- Аудитория: новостные каналы.

#### Текст

FileHop — приложение для Windows 10/11 для передачи файлов между телефоном и компьютером в локальной сети. Без облака, аккаунта и телеметрии. На компьютере открывается QR-код, телефон открывает страницу в браузере и отправляет файлы. Отдельное приложение на телефон не нужно. Есть передача между компьютерами с подтверждением и буфер обмена для текста. HTTP без TLS, только доверенная сеть. Лицензия MIT, установщик MSI, исходный код открыт. Релиз: https://github.com/dsaakaner/FileHop/releases/latest

#### Чек-лист

- [ ] Текст не длиннее 100 слов.
- [ ] Ссылка на релиз открывается.
- [ ] Указана модель угроз.
- [ ] Нет эмодзи.
- [ ] Согласована публикация с администратором канала.

### 5.2. Средний вариант

- Язык: русский.
- Объём: 150–250 слов.
- Рекомендуемое время: четверг, 09:00 UTC (12:00 МСК).
- Теги: #opensource #tauri #rust #filesharing.
- Ссылки: релиз, профиль разработчика.
- Аудитория: каналы про разработку и open source.

#### Текст

FileHop — небольшая утилита для Windows 10/11, которая передаёт файлы по локальной сети.

Телефону не нужно отдельное приложение: компьютер показывает QR-код, телефон открывает страницу в браузере, и можно отправить один или несколько файлов. В обратную сторону работает очередь с отдельной ссылкой и токеном на каждый файл. Можно отправить несколько файлов сразу и видеть статус каждого; незавершённую загрузку можно отменить. Между компьютерами передача идёт с явным подтверждением получателя.

Приложение собрано на Tauri v2, Rust, axum и SvelteKit. HTTP-сервер слушает TCP 7431, discovery — UDP 7433. Установщик MSI рассчитан на Windows 10/11 и WebView2. Буфер обмена только для текста и выключен по умолчанию. Входящая очередь ограничена 32 элементами и 4 ГиБ, TTL — 30 минут. Телеметрии и облака нет, аккаунт не нужен, лицензия MIT, код открыт. Приложение не требует интернета.

Модель угроз честная: HTTP без TLS, доверенная локальная сеть, код доступа не заменяет шифрование. Не выставляйте приложение в интернет.

Релиз: https://github.com/dsaakaner/FileHop/releases/latest
Исходный код: https://github.com/dsaakaner/FileHop

Поддержать разработчика: https://boosty.to/xdavid/donate

#### Чек-лист

- [ ] Объём в пределах 150–250 слов.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Указана модель угроз.
- [ ] Нет эмодзи.
- [ ] Согласована публикация с администратором канала.

### 5.3. Технический вариант

- Язык: русский.
- Объём: 300–500 слов.
- Рекомендуемое время: пятница, 09:00 UTC (12:00 МСК).
- Теги: #rust #tauri #selfhosted #security.
- Ссылки: релиз, репозиторий, профиль разработчика.
- Аудитория: каналы про Rust, Tauri и безопасность.

#### Текст

FileHop — приложение для Windows 10/11, которое передаёт файлы между телефоном и компьютером и между двумя компьютерами в локальной сети. Проект вырос из простого сценария: показать на компьютере QR-код, открыть на телефоне страницу в браузере и отправить файлы без облака и аккаунта.

Архитектура: Tauri v2, Rust, axum, SvelteKit. HTTP-сервер слушает TCP 7431, discovery работает по UDP 7433 через broadcast. Мобильная страница отдаётся тем же сервером, поэтому отдельное приложение на телефон не нужно. Ссылка содержит адрес и код доступа. Для отправки с компьютера на телефон используется очередь: у каждого файла своя ссылка и download-токен с TTL 10 минут. Для передачи между компьютерами получатель явно подтверждает приём и видит имя файла, размер и IP отправителя. Крупные файлы не записываются на диск получателя сверх staging-буфера до согласия.

Ограничения: входящая очередь — 32 элемента и 4 ГиБ, TTL 30 минут. Буфер обмена — только текст, тело запроса 128 КиБ, история 30 элементов, дедупликация 120 секунд. Буфер выключен по умолчанию. Временные файлы создаются с управляемыми префиксами и очищаются при успехе, отказе, таймауте или ошибке чтения.

Безопасность: HTTP без TLS, доверенная локальная сеть, код доступа не заменяет шифрование, discovery без аутентификации. В рамках двух аудитов кода исправили несколько вещей: код доступа перестал отдаваться через `/api/status`, проверка кода стала происходить до записи тела запроса, убрали лишний CORS, добавили валидацию IP из discovery-beacon и явное согласие получателя для PC-to-PC. Второй аудит выявил регресс контраста в темах; токены вернули в обычный `<style>` компонента и добавили статический guard в CI.

Отдельно стоит close guard: при несохранённых файлах приложение показывает диалог «Сохранить / Не сохранять / Отмена». UI подтверждает активность каждые 2 секунды, а fallback-таймер на 7 секунд срабатывает только при зависшем интерфейсе и приостанавливается во время нативного диалога сохранения.

Сейчас в проекте 63 теста: юнит-тесты и интеграционные тесты HTTP-роутера. CI проверяет `cargo fmt`, `cargo clippy` с `-D warnings`, `cargo check`, `cargo test`, `npm run check` и контраст тем. Отдельно проверяется кодировка UTF-8 без BOM.

Релиз: https://github.com/dsaakaner/FileHop/releases/latest
Репозиторий: https://github.com/dsaakaner/FileHop

Поддержать разработчика: https://boosty.to/xdavid/donate

#### Чек-лист

- [ ] Объём в пределах 300–500 слов.
- [ ] Технические детали соответствуют README.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.
- [ ] Согласована публикация с администратором канала.

---

## 6. Хабр / VC.ru

- Язык: русский.
- Формат: лонгрид.
- Объём: 1500–2500 слов.
- Рекомендуемое время: Хабр — среда, 06:00 UTC (09:00 МСК); VC.ru — четверг, 06:00 UTC (09:00 МСК).
- Теги: Tauri, Rust, Svelte, локальная сеть, передача файлов, open source.
- Хабы: «Разработка», «Open source», «Rust», «Безопасность».
- Ссылки: релиз, репозиторий, профиль разработчика.
- Категория: разработка, open source.

### Заголовок

Как я создал приложение для передачи файлов в локальной сети

### Текст

## Предыстория

Идея появилась из бытовой задачи. Нужно было скинуть несколько фотографий и документов с телефона на компьютер. Казалось бы, что сложного. Но каждый раз приходилось выбирать между неудобствами.

Мессенджер сжимал изображения и терял качество. Облачный диск требовал загрузки на чужой сервер, а потом скачивания обратно. Почта ограничивала размер. USB-кабель был не всегда под рукой, а беспроводные решения часто требовали установки приложения на телефон или настройки сервера.

При этом оба устройства уже находились в одной локальной сети. Значит, файл можно было передать напрямую. Не хватало простого инструмента, который делает это без облака, аккаунта и лишних шагов.

Так начался FileHop.

Я не первый, кто решает эту задачу. Есть LocalSend, Syncthing, AirDrop, Nearby Share и десятки небольших утилит. У каждого решения свой сценарий. AirDrop и Nearby Share привязаны к экосистеме. Syncthing хорош для постоянной синхронизации, но это не ad-hoc передача одного файла. Облачные диски решают задачу, но требуют загрузки на чужой сервер. FileHop не пытается заменить всё сразу. Его ниша — Windows-компьютер и телефон в одной сети, без установки мобильного приложения.

## Задача

Я сформулировал несколько требований.

Во-первых, телефон не должен требовать отдельного приложения. Достаточно браузера. Во-вторых, компьютер должен показывать QR-код или ссылку, по которой открывается страница приёма. В-третьих, приложение должно работать в локальной сети и не зависеть от интернета. В-четвёртых, передача должна быть понятной: видно, какой файл отправляется, сколько осталось, что произошло при ошибке.

Отдельно я решил, что не буду обещать безопасность, которой нет. FileHop работает по HTTP без TLS. Это нормально для доверенной домашней или офисной сети, но не для публичного интернета. Код доступа снижает риск случайного подключения, но не заменяет шифрование. Эта оговорка стала частью продукта, а не сноской мелким шрифтом.

## Выбор стека

Я выбрал Tauri v2. До этого рассматривал Electron, но для небольшой утилиты не хотелось тащить полноценный Chromium и большой установщик. Tauri использует системный WebView2, а бэкенд пишется на Rust. Для Windows это практичный вариант: WebView2 уже есть на большинстве актуальных систем, а установщик остаётся компактным.

Бэкенд собран на Rust. HTTP-слой — axum. Интерфейс — SvelteKit. Такое сочетание дало несколько преимуществ. Rust отвечает за сеть, файлы, лимиты и состояние. axum даёт предсказуемый HTTP-сервер и удобные тесты. SvelteKit позволяет быстро собрать десктопный интерфейс и мобильную страницу, которую отдаёт тот же сервер.

У выбора есть и цена. Tauri добавляет свои сложности: WebView2 может вести себя по-разному, а разработка на Rust требует больше времени, чем на JavaScript. Приложение получилось Windows-only. Это осознанное ограничение: я не хотел обещать кроссплатформенность, которую не тестировал.

## Архитектура

FileHop запускает HTTP-сервер на TCP-порту 7431. Для обнаружения устройств используется UDP-порт 7433: beacon уходит с каждого подходящего LAN-интерфейса на направленный broadcast подсети, а VPN и виртуальные адаптеры исключаются из выбора. При первом запуске приложение создаёт правила брандмауэра для TCP 7431 и UDP 7433, если есть права администратора; без них показывает состояние и команды для ручного добавления. Профиль «Общедоступная» не блокирует FileHop сам по себе, но в гостевых и корпоративных сетях возможна изоляция клиентов. Если автоматический выбор IP ошибается из-за VPN, IP-адрес для QR и beacon можно задать вручную в настройках; изоляцию клиентов ручной IP не обходит.

Мобильная страница отдаётся тем же сервером. Пользователь сканирует QR-код, открывает ссылку в браузере и выбирает файлы. Отдельное приложение на телефон не нужно. Ссылка содержит адрес и код доступа.

Для отправки с компьютера на телефон есть очередь. Каждый файл получает отдельную ссылку и download-токен. Токен живёт 10 минут. Элемент можно убрать из очереди, и его токен отзывается, не затрагивая остальные ссылки. Токен привязан к конкретному элементу очереди. Это важная деталь: пользователь не должен терять всю очередь из-за одного отменённого файла. Временные файлы приложения создаются с управляемыми префиксами и очищаются при успехе, отказе, таймауте или ошибке чтения.

Передача между компьютерами устроена иначе. Получатель видит имя файла, размер и IP отправителя и явно выбирает «Принять» или «Отклонить». Крупные файлы не записываются на диск получателя сверх ограниченного staging-буфера до согласия. Если получатель не отвечает, срабатывает таймаут.

Буфер обмена вынесен на отдельную вкладку. Это только текст, только по явному включению и только в памяти. История ограничена 30 элементами, тело запроса — 128 КиБ, одинаковый текст дедуплицируется в течение 120 секунд. Автоматической push-доставки нет: получатель сам запрашивает текст.

Ещё одна деталь — диалог закрытия. Если остались несохранённые входящие файлы или ожидающие подтверждения, приложение показывает «Сохранить», «Не сохранять» и «Отмена». Пока диалог открыт, интерфейс подтверждает активность каждые 2 секунды. Предохранительный таймер на 7 секунд срабатывает только при зависшем UI. Во время нативного диалога сохранения он приостановлен.

## Что появилось к версии 0.2.x

К релизу 0.2.2 приложение заметно выросло.

Появилась мультифайловая отправка с телефона: очередь, статус каждого файла, общий итог и отмена текущей загрузки. Если сервер уже принял файл, клиент показывает его как отправленный, а не как отменённый.

Появилась очередь отправки с компьютера на телефон с отдельными ссылками и токенами.

Передача между компьютерами получила явное согласие получателя, прогресс и отмену.

Буфер обмена стал отдельной вкладкой с историей, копированием и очисткой.

Диалог закрытия научился различать несохранённые входящие файлы, ожидающие подтверждения передачи и ожидающие подтверждения текста.

## Первый аудит

Первый этап аудита показал, что некоторые вещи выглядели безопаснее, чем были на самом деле.

Код доступа мог утекать через `/api/status`. Проверка кода выполнялась после начала записи тела запроса. CORS был лишним. IP-адреса из discovery-beacon не проверялись. Для передачи между компьютерами не хватало явного согласия получателя.

Эти пункты закрыли до релиза. Код доступа перестал отдаваться через статус. Проверка кода стала происходить раньше обработки тела. Лишний CORS убрали. IP из beacon начали валидировать. Для PC-to-PC появилось подтверждение получателя.

Главный урок: модель угроз нужно писать до кода, а не после. Когда требования размыты, любая функция может незаметно расширить поверхность атаки.

## Второй аудит

Второй этап нашёл проблему уже в новом коде. Самым заметным стал регресс контраста в темах.

Токены цвета перенесли в `<svelte:head><style>`, и в какой-то момент текст в светлой и тёмной темах стал недостаточно контрастным. Исправление было не косметическим: токены вернули в обычный `<style>` компонента, добавили явные цвета для текста и статический guard в CI, который проверяет контраст.

Этот случай хорошо показывает, что качество интерфейса — часть безопасности и доступности. Если пользователь не видит текст предупреждения о доверенной сети, это не мелочь.

## Тесты и надёжность

Сейчас в проекте 63 теста: юнит-тесты и интеграционные тесты HTTP-роутера. Они проверяют лимиты очереди, дедупликацию буфера, валидацию discovery-beacon, санитизацию имён файлов, close guard, отмену и вложенные сохранения.

В CI запускаются `cargo fmt --check`, `cargo clippy` с `-D warnings`, `cargo check`, `cargo test`, `npm run check` и статическая проверка контраста тем. Отдельно проверяется кодировка: UTF-8 без BOM и без символа замены.

Тесты не делают приложение идеальным. Но они ловят регрессии в тех местах, где ошибка стоит дорого: лимиты, очистка временных файлов, закрытие приложения, отказ получателя. Отдельные тесты проверяют, что отмена close guard действительно отменяет fallback, а вложенные сохранения не приводят к преждевременному закрытию. Это не абстрактная надёжность, а конкретные сценарии, которые ломались по мере роста приложения.

## Модель угроз и ограничения

FileHop рассчитан на доверенную локальную сеть.

Что это значит на практике:

- трафик идёт по HTTP без TLS;
- код доступа защищает от случайного подключения, но не заменяет шифрование и аутентификацию;
- discovery-beacon не аутентифицирован;
- буфер обмена передаёт текст по обычному HTTP и включается только вручную;
- приложение не стоит выставлять в интернет или использовать в недоверенной сети.

Ограничения тоже честные:

- Windows 10/11, без macOS и Linux;
- отдельного мобильного приложения нет, только браузер;
- UDP broadcast может блокироваться, а в гостевых и корпоративных Wi-Fi возможна изоляция клиентов: тогда нужен ручной IP или проводная сеть. Правила брандмауэра для TCP 7431 и UDP 7433 создаются при первом запуске, если есть права администратора; профиль «Общедоступная» сам по себе не блокирует FileHop;
- старые клиенты, не поддерживающие актуальный протокол, получают явный ответ 426 Upgrade Required;
- облака, аккаунта и телеметрии нет.

## Компромиссы

Я сознательно не добавлял TLS. В локальной сети с самоподписанными сертификатами он создаёт больше вопросов, чем решает, а обещать «полную безопасность» было бы нечестно. Вместо этого приложение явно говорит, для какой среды оно предназначено.

Я не стал делать мобильное приложение. Браузерная страница проще в поддержке и не требует установки. Цена — зависимость от браузера телефона и некоторые ограничения secure context.

Я не стал делать синхронизацию папок. FileHop — про ad-hoc передачу файлов, а не про постоянную синхронизацию. Для синхронизации есть другие инструменты, и конкурировать с ними в рамках небольшой утилиты было бы странно.

Я не стал добавлять аккаунт и облако. Это ограничивает сценарии, но сохраняет главное свойство: данные не уходят третьей стороне.

Ещё один компромисс — отсутствие постоянного сервера. FileHop запускается, когда нужен, и завершает работу вместе с приложением. Это упрощает модель угроз и снижает вероятность, что забытый сервер останется открытым в сети. Цена — нельзя просто оставить ссылку и уйти; компьютер должен быть включён.

## Уроки

Первый урок — начинать с узкого сценария. Один QR-код, одна страница, одна передача. Потом можно добавлять очередь, буфер и подтверждения.

Второй урок — писать модель угроз и ограничения до релиза. Пользователь должен понимать, что приложение не шифрует трафик, до того как нажмёт «Отправить».

Третий урок — аудит нужен дважды: до релиза и после появления новых функций. Новый код приносит новые ошибки, даже если старые уже исправлены.

Четвёртый урок — тесты на границы. Лимиты, TTL, очистка временных файлов и закрытие приложения — это места, где ошибка особенно заметна.

Пятый урок — не обещать больше, чем есть. Лучше честное «HTTP без TLS, доверенная сеть», чем красивое «безопасно» без объяснений.

## Что я бы сделал иначе

Если начинать заново, я бы раньше зафиксировал модель угроз в отдельном документе и добавил проверки безопасности в CI до появления первых сетевых функций. Многие находки первого аудита были очевидны на уровне требований: не отдавать код доступа в статусе, проверять код до чтения тела, валидировать данные из discovery. Их можно было предотвратить, а не исправлять.

Я бы также раньше разделил ответственность между HTTP-слоем и состоянием приложения. Сейчас это работает, но некоторые обработчики знают больше, чем должны. Со временем такое смешение усложняет тесты и увеличивает риск регрессий.

И ещё: я бы не откладывал скриншоты и документацию на конец. Честный README и понятные ограничения оказались не маркетингом, а частью продукта. Пользователь должен понимать, что скачивает, до первого запуска.

## Релиз

FileHop распространяется по лицензии MIT. Установщик MSI рассчитан на Windows 10/11 и WebView2. Актуальный релиз и исходный код доступны на GitHub:

- релиз: https://github.com/dsaakaner/FileHop/releases/latest
- репозиторий: https://github.com/dsaakaner/FileHop

Если хотите поддержать разработчика, это можно сделать через профиль «Давид Саакян» на Boosty: https://boosty.to/xdavid/donate. Поддержка добровольная и не влияет на функции приложения.

### Вариант для VC.ru

Заголовок можно оставить тем же. Для VC.ru лучше подойдёт более прикладной первый абзац:

«FileHop — небольшая утилита для Windows, которая передаёт файлы по локальной сети без облака и аккаунта. Я собрал её на Tauri, Rust и SvelteKit. В этом тексте — история проекта, два аудита безопасности, компромиссы и ограничения, о которых лучше сказать прямо.»

### Чек-лист

- [ ] Объём в пределах 1500–2500 слов.
- [ ] Проверены факты о портах, лимитах и тестах.
- [ ] Указана модель угроз без обещаний безопасности.
- [ ] Проверены ссылки релиза и Boosty.
- [ ] Нет эмодзи.
- [ ] Добавлены обложка и теги.
- [ ] Черновик сохранён до публикации.

---

## 7. GitHub Discussions / Awesome-списки

- Язык: английский.
- Объём: 50–100 слов на вариант.
- Рекомендуемое время: вторник, 09:00 UTC.
- Теги: awesome-tauri, awesome-selfhosted, awesome-rust.
- Ссылки: релиз, репозиторий, профиль разработчика.
- Категория: open source, local-first.

### Вариант для awesome-tauri

FileHop is an MIT-licensed Windows app for transferring files between a phone and a PC, or between two PCs, over the local network. It uses Tauri v2 with a Rust/axum backend and a SvelteKit UI. The phone opens a browser page from a QR code, so no mobile app is required. No account, cloud, or telemetry. Intended for trusted LANs; HTTP without TLS.

- https://github.com/dsaakaner/FileHop
- https://github.com/dsaakaner/FileHop/releases/latest

### Вариант для awesome-selfhosted

FileHop is a LAN file-transfer utility for Windows 10/11, not a hosted service. It runs a local HTTP server on TCP 7431 and discovers devices over UDP 7433. Send files from a phone via a browser page, or between two PCs with explicit consent. Tauri v2, Rust, SvelteKit, MIT. No cloud, account, or telemetry. Trusted LAN only; HTTP without TLS.

- https://github.com/dsaakaner/FileHop

Примечание: awesome-selfhosted может отклонить заявку, потому что FileHop — локальная утилита, а не self-hosted сервис. В этом случае стоит ограничиться awesome-tauri, awesome-rust и подборками Windows-приложений.

### Вариант для awesome-rust

FileHop is a Windows LAN file-transfer app built with Rust, axum, and Tauri v2. It serves a browser page for phones, transfers files between two PCs with explicit consent, and includes an opt-in text clipboard. No cloud, account, or telemetry. MIT licensed. Trusted LAN only; HTTP without TLS.

- https://github.com/dsaakaner/FileHop

### Чек-лист

- [ ] Проверены правила списка и формат заявки.
- [ ] Ссылка на репозиторий открывается.
- [ ] Указана лицензия MIT.
- [ ] Нет эмодзи.
- [ ] Для awesome-selfhosted отдельно проверено, что проект не считается hosted-сервисом.
- [ ] Подготовлено короткое описание для PR.
