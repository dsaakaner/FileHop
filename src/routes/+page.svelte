<script lang="ts">
    import { onMount } from 'svelte';
    import { listen, type UnlistenFn } from '@tauri-apps/api/event';
    import { save, open } from '@tauri-apps/plugin-dialog';
    import { invoke } from '@tauri-apps/api/core';
    import QRCode from 'qrcode';
    import { fly, fade } from 'svelte/transition';
    import type {
        AppSettings,
        ClipboardItem,
        ClipboardPcIncomingRequest,
        CloseGuardState,
        CloseRequestedPayload,
        DeviceInfo,
        DownloadTokenStatus,
        FileReceivedPayload,
        IncomingTransferRequest,
        ServerStatus,
        StatusResponse,
        TransferCompletePayload,
        TransferProgressPayload
    } from '$lib/types';

    let activeTab: 'devices' | 'qr' | 'clipboard' | 'settings' = 'devices';
    let qrMode: 'receive' | 'send' = 'receive';
    let qrCode = '---';
    let qrDataUrl = '';
    let sendUrl = '';
    let localIp = '...';
    let qrError = '';
    let devices: DeviceInfo[] = [];
    let updateInterval: ReturnType<typeof setInterval> | null = null;
    let theme: AppSettings['theme'] = 'system';
    let settings: AppSettings | null = null;
    let settingsLoaded = false;
    let manualIp = '';
    let saveStatus = '';
    let sendStatus = '';
    let isDragging = false;
    type SendItemState = 'preparing' | 'ready' | 'downloaded' | 'expired' | 'error';
    interface SendQueueItem {
        id: string;
        path: string;
        name: string;
        size: number;
        token: string;
        url: string;
        state: SendItemState;
        error: string;
        createdAt: number;
    }
    let sendQueue: SendQueueItem[] = [];
    let activeSendId = '';
    let activeSendItem: SendQueueItem | null = null;
    let sendQueueSeq = 0;
    let sendPollBusy = false;
    const removedSendIds = new Set<string>();
    const DOWNLOAD_TOKEN_TTL_SECS = 600;
    $: activeSendItem = sendQueue.find((item) => item.id === activeSendId) ?? null;
    let toasts: Array<{id: number, message: string, type: 'info' | 'success' | 'error'}> = [];
    let toastId = 0;
    let closeDialogOpen = false;
    let closeDialogIncoming = 0;
    let closeDialogPendingPc = 0;
    let closeDialogPendingPcClipboard = 0;
    let closeDialogBusy = false;
    let closeDialogStatus = '';
    let closeAckInterval: ReturnType<typeof setInterval> | null = null;
    async function ackCloseGuard() {
        try { await invoke('ack_close_guard'); } catch (_) {}
    }
    function startCloseAckLoop() {
        stopCloseAckLoop();
        void ackCloseGuard();
        closeAckInterval = setInterval(() => { void ackCloseGuard(); }, 2000);
    }
    function stopCloseAckLoop() {
        if (closeAckInterval) {
            clearInterval(closeAckInterval);
            closeAckInterval = null;
        }
    }
    let clipboardHistory: ClipboardItem[] = [];
    let clipboardText = '';
    let clipboardStatus = '';
    let clipboardWarningOpen = false;
    let clipboardBusy = false;
    let pcClipboardRequests: ClipboardPcIncomingRequest[] = [];
    let clipboardTargetIp = '';
    let transferProgress: {filename: string, percent: number, visible: boolean} = {filename: '', percent: 0, visible: false};
    let incomingQueue: FileReceivedPayload[] = [];
    let activeIncoming: FileReceivedPayload | null = null;
    let pcRequests: IncomingTransferRequest[] = [];
    let settingsError = '';
    let appVersion = '';
    let supportStatus = '';
    let serverStatus: ServerStatus | null = null;
    let firewallCheckStatus = '';
    const supportLinks = [
        { key: 'boosty', label: 'Boosty', url: 'https://boosty.to/xdavid/donate' }
    ];

    function showToast(message: string, type: 'info' | 'success' | 'error' = 'info') {
        const id = ++toastId;
        toasts = [...toasts, { id, message, type }];
        setTimeout(() => { toasts = toasts.filter(t => t.id !== id); }, 3000);
    }

    let saveTimeout: ReturnType<typeof setTimeout> | undefined;
    $: if (settingsLoaded) {
        if (saveTimeout) clearTimeout(saveTimeout);
        saveTimeout = setTimeout(async () => {
            try {
                await invoke<AppSettings>('update_settings', { theme, manualIp });
                settingsError = '';
            }
            catch (e) {
                settingsError = typeof e === 'string' ? e : String(e);
                console.error('Settings error:', e);
            }
        }, 500);
    }

    function isDarkTheme(t: string): boolean {
        return t === 'dark' || (t === 'system' && !!window.matchMedia?.('(prefers-color-scheme: dark)').matches);
    }

    function applyTheme(t: string) {
        const root = document.documentElement;
        const isDark = isDarkTheme(t);
        if (isDark) {
            root.setAttribute('data-theme', 'dark');
            document.body.className = 'theme-dark';
        } else {
            root.setAttribute('data-theme', 'light');
            document.body.className = 'theme-light';
        }
        if (qrDataUrl) {
            if (qrMode === 'receive') { void generateQR(true); }
            else if (sendUrl) { void generateSendQR(true); }
        }
    }

    $: applyTheme(theme);

    async function generateQR(force = false) {
        if (qrCode === '---' || !localIp || localIp === '127.0.0.1') return;
        if (!force && qrMode !== 'receive') return;
        const isDark = isDarkTheme(theme);
        qrDataUrl = await QRCode.toDataURL(`http://${localIp}:7431?code=${qrCode}`, { width: 220, margin: 2, color: { dark: isDark ? '#ffffff' : '#0f172a', light: isDark ? '#0f172a' : '#ffffff' }, errorCorrectionLevel: 'M' });
        qrError = '';
    }

    async function generateSendQR(force = false) {
        if (!sendUrl) return;
        if (!force && qrMode !== 'send') return;
        const isDark = isDarkTheme(theme);
        qrDataUrl = await QRCode.toDataURL(sendUrl, { width: 220, margin: 2, color: { dark: isDark ? '#ffffff' : '#0f172a', light: isDark ? '#0f172a' : '#ffffff' }, errorCorrectionLevel: 'M' });
    }

    async function loadData() {
        try {
            const s = await invoke<AppSettings>('get_settings');
            settings = s;
            if (!settingsLoaded) {
                theme = s.theme || 'system';
                manualIp = s.manual_ip || '';
                settingsLoaded = true;
            }
        } catch (e) { console.error("Settings error:", e); }

        let serverOk = false;
        try {
            const status = await invoke<ServerStatus>('get_server_status');
            serverStatus = status;
            if (status.http_ok) {
                serverOk = true;
                qrError = '';
            } else {
                serverOk = false;
                qrError = status.http_error || 'Сервер недоступен (порт 7431)';
            }
        } catch {
            serverStatus = null;
        }

        if (serverOk) {
            try {
                const code = await invoke<string>('get_access_code');
                if (code) qrCode = code;
            } catch (e) { console.error("Access code error:", e); }

            try {
                const ip = await invoke<string>('get_active_ip');
                if (ip) localIp = ip;
            } catch { /* ignore */ }

        }

        if (serverOk && qrCode !== '---' && localIp && localIp !== '127.0.0.1') {
            void generateQR();
        }

        try { devices = await invoke<DeviceInfo[]>('get_devices'); } catch (e) { console.error("Devices error:", e); }
        void refreshSendQueueStatuses();
    }

    function sendItemStateLabel(item: SendQueueItem): string {
        switch (item.state) {
            case 'preparing': return 'Ожидает подготовки';
            case 'ready': return 'Готово к скачиванию на устройстве';
            case 'downloaded': return 'Скачано';
            case 'expired': return 'Истёк';
            case 'error': return 'Ошибка подготовки';
            default: return 'Неизвестно';
        }
    }

    function formatSendSize(bytes: number): string {
        if (!bytes || bytes <= 0) return '';
        if (bytes < 1024) return `${bytes} Б`;
        if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} КБ`;
        if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(2)} МБ`;
        return `${(bytes / 1024 / 1024 / 1024).toFixed(2)} ГБ`;
    }

    function updateSendItem(id: string, patch: Partial<SendQueueItem>) {
        sendQueue = sendQueue.map((item) => item.id === id ? { ...item, ...patch } : item);
    }

    async function ensureLocalIp(): Promise<string> {
        if (localIp && localIp !== '...' && localIp !== '127.0.0.1') return localIp;
        try {
            const ip = await invoke<string>('get_active_ip');
            if (ip) localIp = ip;
        } catch { /* ignore */ }
        return localIp;
    }

    function selectSendItem(id: string) {
        const item = sendQueue.find((entry) => entry.id === id);
        if (!item) return;
        activeSendId = id;
        sendUrl = item.state === 'expired' ? '' : item.url;
        qrDataUrl = '';
        if (sendUrl) void generateSendQR(true);
    }

    async function prepareSendItem(id: string) {
        const item = sendQueue.find((entry) => entry.id === id);
        if (!item) return;
        try {
            const token = await invoke<string>('prepare_file_for_download', { filePath: item.path });
            if (removedSendIds.has(id)) {
                try { await invoke('revoke_download_token', { token }); } catch { /* ignore */ }
                return;
            }
            const url = `http://${localIp}:7431/download?token=${token}`;
            updateSendItem(id, { token, url, state: 'ready', createdAt: Math.floor(Date.now() / 1000) });
            if (activeSendId === id) {
                sendUrl = url;
                qrDataUrl = '';
                await generateSendQR(true);
            }
        } catch (err) {
            if (removedSendIds.has(id)) return;
            updateSendItem(id, { state: 'error', error: String(err) });
        }
    }

    async function selectFilesForSend(filePaths?: string[]) {
        let paths = filePaths;
        if (!paths) {
            const selected = await open({ multiple: true });
            if (!selected) return;
            paths = selected;
        }
        const uniquePaths = paths.filter((path, index) => paths.indexOf(path) === index);
        if (uniquePaths.length === 0) return;
        await ensureLocalIp();

        const newItems: SendQueueItem[] = uniquePaths.map((path) => ({
            id: `send-${++sendQueueSeq}`,
            path,
            name: path.split(/[\\/]/).pop() || 'файл',
            size: 0,
            token: '',
            url: '',
            state: 'preparing',
            error: '',
            createdAt: 0
        }));
        sendQueue = [...sendQueue, ...newItems];
        if (!activeSendId || !sendQueue.some((item) => item.id === activeSendId)) {
            activeSendId = newItems[0].id;
            sendUrl = '';
            qrDataUrl = '';
        }
        sendStatus = newItems.length === 1 ? 'Подготовка файла...' : `Подготовка файлов: ${newItems.length}...`;

        await Promise.all(newItems.map((item) => prepareSendItem(item.id)));

        const prepared = newItems.filter((item) => sendQueue.find((entry) => entry.id === item.id)?.state === 'ready').length;
        const failed = newItems.filter((item) => sendQueue.find((entry) => entry.id === item.id)?.state === 'error').length;
        if (prepared > 0) {
            sendStatus = prepared === 1 ? 'Файл готов к скачиванию.' : `Готово к скачиванию файлов: ${prepared}.`;
            showToast(prepared === 1 ? 'Файл готов к отправке' : `Файлов готово: ${prepared}`, 'success');
        } else if (failed > 0) {
            sendStatus = failed === 1 ? 'Не удалось подготовить файл.' : `Не удалось подготовить файлов: ${failed}.`;
            showToast('Ошибка подготовки файлов', 'error');
        } else {
            sendStatus = '';
        }
    }

    async function removeSendItem(id: string) {
        const item = sendQueue.find((entry) => entry.id === id);
        if (!item) return;
        removedSendIds.add(id);
        sendQueue = sendQueue.filter((entry) => entry.id !== id);
        if (activeSendId === id) {
            const next = sendQueue.find((entry) => entry.state === 'ready') || sendQueue[0] || null;
            activeSendId = next?.id || '';
            sendUrl = next && next.state !== 'expired' ? next.url : '';
            qrDataUrl = '';
            if (sendUrl) void generateSendQR(true);
        }
        if (item.token) {
            try { await invoke<boolean>('revoke_download_token', { token: item.token }); }
            catch { showToast('Не удалось отозвать ссылку', 'error'); }
        }
        if (item.state === 'preparing') {
            sendStatus = 'Подготовка файла отменена.';
            showToast('Подготовка отменена', 'info');
        } else {
            sendStatus = 'Файл убран из очереди.';
            showToast('Файл убран из очереди', 'info');
        }
    }

    async function refreshSendQueueStatuses() {
        if (sendPollBusy || qrMode !== 'send') return;
        if (!sendQueue.some((item) => item.token && item.state !== 'expired')) return;
        sendPollBusy = true;
        try {
            const statuses = await invoke<DownloadTokenStatus[]>('list_download_tokens');
            const byToken = new Map(statuses.map((status) => [status.token, status]));
            const now = Math.floor(Date.now() / 1000);
            let newlyDownloaded = '';
            let newlyExpired = '';
            sendQueue = sendQueue.map((item) => {
                if (!item.token || item.state === 'expired') return item;
                const status = byToken.get(item.token);
                if (!status) {
                    newlyExpired = item.name;
                    return { ...item, state: 'expired', url: '' };
                }
                if (status.createdAt > 0 && now - status.createdAt >= DOWNLOAD_TOKEN_TTL_SECS) {
                    newlyExpired = item.name;
                    return { ...item, state: 'expired', url: '' };
                }
                if (status.downloaded && item.state !== 'downloaded') {
                    newlyDownloaded = item.name;
                    return { ...item, state: 'downloaded', size: status.size || item.size };
                }
                if (status.size > 0 && status.size !== item.size) {
                    return { ...item, size: status.size };
                }
                return item;
            });
            if (newlyDownloaded) showToast(`Файл скачан: ${newlyDownloaded}`, 'success');
            else if (newlyExpired) showToast(`Срок ссылки истёк: ${newlyExpired}`, 'info');
            const current = sendQueue.find((item) => item.id === activeSendId);
            if (current?.state === 'expired') {
                sendUrl = '';
                qrDataUrl = '';
                sendStatus = 'Срок ссылки истёк. Добавьте файл заново.';
            } else if (current?.url) {
                sendUrl = current.url;
            }
        } catch (e) {
            console.error('Download status error:', e);
        } finally {
            sendPollBusy = false;
        }
    }

    function switchQrMode(mode: 'receive' | 'send') {
        qrMode = mode;
        qrDataUrl = '';
        sendStatus = '';
        if (mode === 'receive') {
            sendUrl = '';
            void generateQR();
            return;
        }
        if (!sendQueue.some((item) => item.id === activeSendId) && sendQueue.length > 0) {
            activeSendId = sendQueue[0].id;
        }
        const current = sendQueue.find((item) => item.id === activeSendId);
        sendUrl = current && current.state !== 'expired' ? current.url : '';
        if (sendUrl) void generateSendQR(true);
    }

    async function writeClipboardText(text: string): Promise<boolean> {
        try {
            if (navigator.clipboard && window.isSecureContext) {
                await navigator.clipboard.writeText(text);
            } else {
                const field = document.createElement('textarea');
                field.value = text;
                field.setAttribute('readonly', '');
                field.style.position = 'fixed';
                field.style.opacity = '0';
                document.body.appendChild(field);
                field.select();
                const copied = document.execCommand('copy');
                document.body.removeChild(field);
                if (!copied) throw new Error('copy failed');
            }
            return true;
        } catch {
            return false;
        }
    }

    async function copySendLink(url = sendUrl) {
        if (!url) return;
        if (await writeClipboardText(url)) {
            showToast('Ссылка скопирована', 'success');
        } else {
            showToast('Не удалось скопировать — выделите ссылку вручную', 'info');
        }
    }

    async function copySupportLink(url: string) {
        if (await writeClipboardText(url)) {
            showToast('Ссылка скопирована', 'success');
        } else {
            showToast('Не удалось скопировать ссылку', 'error');
        }
    }

    async function openExternalLink(target: string) {
        supportStatus = '';
        try {
            await invoke('open_external_link', { target });
        } catch (e) {
            supportStatus = typeof e === 'string' ? e : String(e);
            showToast('Не удалось открыть ссылку', 'error');
        }
    }

    function firewallStateLabel(status: ServerStatus | null): string {
        if (!status) return 'состояние неизвестно';
        switch (status.firewall_state) {
            case 'ok': return 'правила TCP 7431 и UDP 7433 найдены';
            case 'missing': return 'правила не найдены';
            case 'partial': return 'найдено только одно из двух правил';
            case 'needs_admin': return 'не удалось создать правила без прав администратора';
            default: return 'состояние неизвестно';
        }
    }

    function discoveryProblem(status: ServerStatus | null): string {
        if (!status) return '';
        const parts: string[] = [];
        if (!status.discovery_receiver_ok && status.discovery_receiver_error) {
            parts.push(`Приём UDP 7433: ${status.discovery_receiver_error}`);
        }
        if (status.discovery_sender_error) {
            parts.push(`Отправка beacon: ${status.discovery_sender_error}`);
        }
        return parts.join(' ');
    }

    async function refreshFirewallStatus() {
        firewallCheckStatus = 'Проверка правил...';
        try {
            const status = await invoke<ServerStatus>('refresh_firewall_status');
            serverStatus = status;
            firewallCheckStatus = '';
            showToast(status.firewall_ok ? 'Правила брандмауэра найдены' : 'Правила брандмауэра не готовы', status.firewall_ok ? 'success' : 'error');
        } catch (e) {
            firewallCheckStatus = typeof e === 'string' ? e : String(e);
        }
    }

    async function copyFirewallCommands() {
        const command = serverStatus?.firewall_manual_command;
        if (!command) return;
        if (await writeClipboardText(command)) {
            showToast('Команды скопированы', 'success');
        } else {
            showToast('Не удалось скопировать команды', 'error');
        }
    }

    async function registerDragDrop(): Promise<() => void> {
        try {
            const { getCurrentWebview } = await import('@tauri-apps/api/webview');
            return await getCurrentWebview().onDragDropEvent((event) => {
                const payload = event.payload;
                if (payload.type === 'enter' || payload.type === 'over') {
                    isDragging = true;
                } else if (payload.type === 'drop') {
                    isDragging = false;
                    const paths = payload.paths || [];
                    if (paths.length > 0 && qrMode === 'send') { void selectFilesForSend(paths); }
                } else {
                    isDragging = false;
                }
            });
        } catch (e) {
            console.error('DragDrop error:', e);
            return () => {};
        }
    }

    async function sendFileToDevice(targetIp: string) {
        const selected = await open({ multiple: false });
        if (!selected) { return; }
        const name = selected.split(/[\\/]/).pop() || 'file';
        transferProgress = { filename: name, percent: 0, visible: true };
        try {
            await invoke('send_file_to_device', { targetIp, filePath: selected });
        } catch (err: unknown) {
            const message = typeof err === 'string' ? err : err instanceof Error ? err.message : String(err);
            showToast('Ошибка: ' + message, 'error');
            transferProgress.visible = false;
        }
    }

    async function cancelTransfer() {
        try {
            await invoke('cancel_send_file');
            showToast('Запрошена отмена передачи', 'info');
        } catch {
            showToast('Не удалось отменить передачу', 'error');
        }
    }

    let queueRefreshTimer: ReturnType<typeof setTimeout> | null = null;
    let queueRefreshInFlight = false;
    let queueRefreshQueued = false;


    async function handleCloseSaveAll() {
        if (closeDialogBusy) return;
        await ackCloseGuard();
        closeDialogBusy = true;
        closeDialogStatus = 'Сохраняю входящие файлы...';
        try {
            while (true) {
                await refreshIncomingQueueNow();
                if (incomingQueue.length === 0) break;
                const item = incomingQueue[0];
                activeIncoming = item;
                const name = item.filename || 'file';
                const dot = name.lastIndexOf('.');
                const ext = dot > 0 && dot < name.length - 1 ? name.slice(dot + 1) : undefined;
                await ackCloseGuard();
                let savingMarked = false;
                try {
                    await invoke('begin_close_guard_save');
                    savingMarked = true;
                    const dest = await save({ defaultPath: name, filters: ext ? [{ name: ext.toUpperCase(), extensions: [ext] }] : undefined });
                    await ackCloseGuard();
                    if (!dest) {
                        closeDialogStatus = 'Сохранение пропущено. Несохранённые файлы остались в очереди.';
                        await refreshIncomingQueueNow();
                        const guard = await invoke<CloseGuardState>('get_close_guard_state');
                        closeDialogIncoming = guard.incoming_count;
                        closeDialogPendingPc = guard.pending_pc_count;
                        closeDialogPendingPcClipboard = guard.pending_pc_clipboard_count;
                        closeDialogBusy = false;
                        return;
                    }
                    closeDialogStatus = 'Сохраняю: ' + name;
                    await ackCloseGuard();
                    await invoke('save_incoming_file', { id: item.id, destPath: dest });
                    await ackCloseGuard();
                    showToast('Файл сохранён', 'success');
                } finally {
                    if (savingMarked) {
                        try { await invoke('end_close_guard_save'); } catch (_) {}
                    }
                    await ackCloseGuard();
                }
            }
            await refreshIncomingQueueNow();
            const guard = await invoke<CloseGuardState>('get_close_guard_state');
            closeDialogIncoming = guard.incoming_count;
            closeDialogPendingPc = guard.pending_pc_count;
            closeDialogPendingPcClipboard = guard.pending_pc_clipboard_count;
            if (guard.has_unsaved) {
                closeDialogStatus = 'Остались несохранённые файлы или ожидающие подтверждения. Закрытие отменено.';
                closeDialogBusy = false;
                return;
            }
            closeDialogStatus = 'Закрываю...';
            stopCloseAckLoop();
            await invoke('allow_window_close');
        } catch (e) {
            console.error('Close save error:', e);
            closeDialogStatus = 'Ошибка сохранения: ' + String(e);
            closeDialogBusy = false;
        }
    }

    async function handleCloseDiscardAll() {
        if (closeDialogBusy) return;
        await ackCloseGuard();
        closeDialogBusy = true;
        closeDialogStatus = 'Отклоняю несохранённые файлы и ожидающие передачи...';
        stopCloseAckLoop();
        try {
            await invoke('discard_unsaved_and_close');
        } catch (e) {
            console.error('Discard/close error:', e);
            try { await invoke('allow_window_close'); } catch (_) {}
        }
    }

    async function handleCloseCancel() {
        if (closeDialogBusy) return;
        stopCloseAckLoop();
        try { await invoke('cancel_close_guard'); } catch (_) {}
        closeDialogOpen = false;
        closeDialogStatus = '';
    }

    async function refreshClipboardHistory() {
        try { clipboardHistory = await invoke<ClipboardItem[]>('get_clipboard_history'); }
        catch (e) { console.error('Clipboard history error:', e); }
    }

    async function requestEnableClipboard() {
        if (!settings) return;
        if (settings.clipboard_warning_ack) {
            clipboardBusy = true;
            try {
                settings = await invoke<AppSettings>('set_clipboard_sync_enabled', { enabled: true, ackWarning: true });
                clipboardStatus = 'Синхронизация буфера включена.';
                await refreshClipboardHistory();
            } catch (e) { clipboardStatus = String(e); }
            finally { clipboardBusy = false; }
            return;
        }
        clipboardWarningOpen = true;
    }

    async function confirmClipboardWarning() {
        clipboardBusy = true;
        try {
            settings = await invoke<AppSettings>('set_clipboard_sync_enabled', { enabled: true, ackWarning: true });
            clipboardWarningOpen = false;
            clipboardStatus = 'Синхронизация буфера включена.';
            await refreshClipboardHistory();
        } catch (e) { clipboardStatus = String(e); }
        finally { clipboardBusy = false; }
    }

    async function disableClipboard() {
        if (!settings) return;
        clipboardBusy = true;
        try {
            settings = await invoke<AppSettings>('set_clipboard_sync_enabled', { enabled: false, ackWarning: false });
            clipboardStatus = 'Синхронизация буфера выключена.';
        } catch (e) { clipboardStatus = String(e); }
        finally { clipboardBusy = false; }
    }

    async function clearClipboardHistory() {
        clipboardBusy = true;
        try {
            await invoke('clear_clipboard_history');
            clipboardHistory = [];
            clipboardStatus = 'История буфера очищена.';
        } catch (e) { clipboardStatus = String(e); }
        finally { clipboardBusy = false; }
    }

    async function saveClipboardText() {
        const text = clipboardText;
        if (!text.trim()) { clipboardStatus = 'Введите текст для сохранения.'; return; }
        clipboardBusy = true;
        try {
            await invoke('push_clipboard_text', { text });
            clipboardText = '';
            clipboardStatus = 'Текст сохранён в буфере.';
            await refreshClipboardHistory();
        } catch (e) { clipboardStatus = String(e); }
        finally { clipboardBusy = false; }
    }

    function clipboardSourceLabel(source: string): string {
        if (!source) return 'Неизвестный источник';
        const [kind, ip] = source.split(':');
        const base = kind === 'desktop' ? 'Этот компьютер' : kind === 'pc' ? 'Компьютер' : kind === 'phone' ? 'Телефон' : 'Устройство';
        return ip ? `${base} (${ip})` : base;
    }

    async function copyClipboardItem(text: string) {
        try {
            if (navigator.clipboard && window.isSecureContext) await navigator.clipboard.writeText(text);
            else {
                const ta = document.createElement('textarea'); ta.value = text; document.body.appendChild(ta); ta.select(); document.execCommand('copy'); document.body.removeChild(ta);
            }
            clipboardStatus = 'Текст скопирован.';
        } catch (_) { clipboardStatus = 'Не удалось скопировать. Выделите текст вручную.'; }
    }

    async function sendClipboardToDevice() {
        if (!clipboardTargetIp) { clipboardStatus = 'Выберите устройство-получатель.'; return; }
        if (!clipboardText.trim()) { clipboardStatus = 'Введите текст для отправки.'; return; }
        clipboardBusy = true;
        try {
            await invoke('send_clipboard_to_device', { targetIp: clipboardTargetIp, text: clipboardText });
            clipboardStatus = 'Текст отправлен на устройство.';
            clipboardText = '';
            await refreshClipboardHistory();
        } catch (e) { clipboardStatus = String(e); }
        finally { clipboardBusy = false; }
    }

    async function respondPcClipboard(id: string, accepted: boolean) {
        try {
            const applied = await invoke<boolean>('respond_pc_clipboard', { id, accepted });
            pcClipboardRequests = pcClipboardRequests.filter(r => r.id !== id);
            if (applied) {
                if (accepted) { await refreshClipboardHistory(); clipboardStatus = 'Текст получен из буфера.'; }
                else { clipboardStatus = 'Текст отклонён.'; }
            } else {
                clipboardStatus = 'Ответ уже не актуален: запрос завершился таймаутом или был обработан.';
            }
        } catch (e) { clipboardStatus = String(e); }
    }

    async function refreshIncomingQueueNow() {
        if (queueRefreshInFlight) {
            queueRefreshQueued = true;
            return;
        }
        queueRefreshInFlight = true;
        try {
            incomingQueue = await invoke<FileReceivedPayload[]>('get_incoming_queue');
            if (!activeIncoming && incomingQueue.length > 0) {
                activeIncoming = incomingQueue[0];
                saveStatus = '';
            }
            if (activeIncoming) {
                const activeId = activeIncoming.id;
                const stillThere = incomingQueue.find((f) => f.id === activeId);
                if (!stillThere) {
                    activeIncoming = incomingQueue[0] || null;
                    saveStatus = '';
                }
            }
        } catch (e) {
            console.error('Queue error:', e);
        } finally {
            queueRefreshInFlight = false;
            if (queueRefreshQueued) {
                queueRefreshQueued = false;
                void refreshIncomingQueueNow();
            }
        }
    }

    function scheduleIncomingQueueRefresh(delay = 150) {
        if (queueRefreshTimer) clearTimeout(queueRefreshTimer);
        queueRefreshTimer = setTimeout(() => {
            queueRefreshTimer = null;
            void refreshIncomingQueueNow();
        }, delay);
    }

    async function respondPcRequest(id: string, accepted: boolean) {
        try {
            const applied = await invoke<boolean>('respond_pc_transfer', { id, accepted });
            pcRequests = pcRequests.filter((r) => r.id !== id);
            if (applied) {
                showToast(accepted ? 'Передача принята' : 'Передача отклонена', accepted ? 'success' : 'info');
            } else {
                showToast('Ответ уже не актуален: передача завершилась таймаутом или была обработана', 'info');
            }
        } catch {
            showToast('Не удалось отправить ответ на передачу', 'error');
        }
    }

    async function rotateCode() {
        try {
            qrCode = await invoke<string>('rotate_access_code');
            qrDataUrl = '';
            await generateQR(true);
            showToast('Код доступа обновлен', 'success');
        } catch {
            showToast('Не удалось обновить код', 'error');
        }
    }

    onMount(() => {
        let disposed = false;
        let unlistenQueue: UnlistenFn | undefined;
        let unlistenPcReq: UnlistenFn | undefined;
        let unlistenTransfer: UnlistenFn | undefined;
        let unlistenProgress: UnlistenFn | undefined;
        let unlistenDrag: UnlistenFn | undefined;
        let unlistenClose: UnlistenFn | undefined;
        let unlistenPcClipboard: UnlistenFn | undefined;

        const mq = window.matchMedia('(prefers-color-scheme: dark)');
        const handleSystemTheme = () => { if (theme === 'system') applyTheme('system'); };
        mq.addEventListener('change', handleSystemTheme);

        (async () => {
            try { appVersion = await invoke<string>('get_app_version'); }
            catch (e) { console.error('Version error:', e); }
            await loadData();
            await refreshIncomingQueueNow();
            await refreshClipboardHistory();
            if (disposed) return;
            updateInterval = setInterval(loadData, 3000);
                        unlistenQueue = await listen<void>('incoming-queue-updated', () => {
                scheduleIncomingQueueRefresh(120);
            });
            unlistenPcReq = await listen<IncomingTransferRequest>('pc-incoming-request', (event) => {
                pcRequests = [...pcRequests, event.payload];
            });
            unlistenTransfer = await listen<TransferCompletePayload>('transfer-complete', (event) => {
                if (!transferProgress.visible) return;
                if (event.payload.status === 'success' || event.payload.status === 'ok') {
                    showToast(event.payload.message || 'Файл успешно отправлен!', 'success');
                } else {
                    showToast('Ошибка: ' + (event.payload.message || 'Неизвестная ошибка'), 'error');
                }
                transferProgress.visible = false;
            });
            unlistenProgress = await listen<TransferProgressPayload>('transfer-progress', (event) => {
                transferProgress.percent = event.payload.percent;
            });

            unlistenClose = await listen<CloseRequestedPayload>('close-requested', async (event) => {
                if (disposed) return;
                closeDialogIncoming = event.payload?.incomingCount ?? 0;
                closeDialogPendingPc = event.payload?.pendingPcCount ?? 0;
                closeDialogPendingPcClipboard = event.payload?.pendingPcClipboardCount ?? 0;
                closeDialogStatus = '';
                closeDialogBusy = false;
                closeDialogOpen = true;
                startCloseAckLoop();
                await refreshIncomingQueueNow();
            });

            unlistenPcClipboard = await listen<ClipboardPcIncomingRequest>('pc-clipboard-request', (event) => {
                if (disposed) return;
                pcClipboardRequests = [...pcClipboardRequests, event.payload];
                showToast('Входящий текст из буфера', 'info');
            });
        })();

        registerDragDrop().then((cleanup) => {
            if (disposed) cleanup();
            else unlistenDrag = cleanup;
        });

        return () => {
            disposed = true;
            if (updateInterval) clearInterval(updateInterval);
            if (queueRefreshTimer) clearTimeout(queueRefreshTimer);
            stopCloseAckLoop();
            mq.removeEventListener('change', handleSystemTheme);
            unlistenQueue?.();
            unlistenPcReq?.();
            unlistenTransfer?.();
            unlistenProgress?.();
            unlistenDrag?.();
            unlistenClose?.();
            unlistenPcClipboard?.();
        };
    });

    async function handleSave() {
        if (!activeIncoming) return;
        saveStatus = 'Открытие диалога...';
        try {
            const filePath = await save({ defaultPath: activeIncoming.filename });
            if (filePath) {
                saveStatus = 'Сохранение...';
                await invoke<string>('save_incoming_file', { id: activeIncoming.id, destPath: filePath });
                showToast('Файл сохранен', 'success');
                await refreshIncomingQueueNow();
                saveStatus = '';
            } else {
                await invoke<void>('discard_incoming_file', { id: activeIncoming.id });
                saveStatus = '';
                await refreshIncomingQueueNow();
                showToast('Сохранение отменено, временный файл удалён', 'info');
            }
        } catch (err) {
            saveStatus = 'Ошибка: ' + err;
            showToast('Ошибка сохранения файла', 'error');
        }
    }

    async function discardIncoming() {
        if (!activeIncoming) return;
        try {
            await invoke('discard_incoming_file', { id: activeIncoming.id });
            await refreshIncomingQueueNow();
            saveStatus = '';
            showToast('Входящий файл отклонён', 'info');
        } catch (e) {
            showToast('Не удалось отклонить файл', 'error');
        }
    }
</script>

<div class="app-layout">
    <aside class="sidebar">
        <div class="logo-section">
            <div class="logo-icon">
                <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8"/>
                    <polyline points="16 6 12 2 8 6"/>
                    <line x1="12" y1="2" x2="12" y2="15"/>
                </svg>
            </div>
            <h1>FileHop</h1>
        </div>
        <nav class="nav-menu">
            <button class:active={activeTab === 'devices'} on:click={() => activeTab = 'devices'}>
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <rect x="2" y="3" width="20" height="14" rx="2" ry="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/>
                </svg>
                <span>Устройства</span>
            </button>
            <button class:active={activeTab === 'qr'} on:click={() => activeTab = 'qr'}>
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/>
                </svg>
                <span>QR-код</span>
            </button>
            <button class:active={activeTab === 'clipboard'} on:click={() => { activeTab = 'clipboard'; refreshClipboardHistory(); }}>
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <rect x="9" y="2" width="6" height="4" rx="1"/><path d="M9 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-3"/>
                </svg>
                <span>Буфер обмена</span>
            </button>
            <button class:active={activeTab === 'settings'} on:click={() => activeTab = 'settings'}>
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/>
                </svg>
                <span>Настройки</span>
            </button>
        </nav>
    </aside>

    <main class="main-content">
        {#if activeTab === 'devices'}
            <div class="panel" in:fade={{ duration: 200 }}>
                <h2>Доступные устройства в сети</h2>
                {#if devices.length === 0}
                    <div class="empty-state" in:fade={{ duration: 300 }}>
                        <div class="empty-icon"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M12 8v4M12 16h.01"/></svg></div>
                        <p class="empty-title">Устройства пока не найдены</p>
                        <p class="empty-subtitle">FileHop ищет другие компьютеры в локальной сети. Проверьте пункты ниже.</p>

                        {#if serverStatus && !serverStatus.firewall_ok}
                            <div class="network-notice">
                                <strong>Брандмауэр:</strong> {firewallStateLabel(serverStatus)}.
                                {#if serverStatus.firewall_message}<p>{serverStatus.firewall_message}</p>{/if}
                                {#if serverStatus.firewall_manual_command}
                                    <pre class="manual-command">{serverStatus.firewall_manual_command}</pre>
                                    <div class="row-actions">
                                        <button class="btn-secondary small-btn" on:click={copyFirewallCommands}>Копировать команды</button>
                                        <button class="btn-secondary small-btn" on:click={refreshFirewallStatus}>Проверить правила</button>
                                    </div>
                                {:else}
                                    <div class="row-actions"><button class="btn-secondary small-btn" on:click={refreshFirewallStatus}>Проверить правила</button></div>
                                {/if}
                            </div>
                        {/if}

                        {#if discoveryProblem(serverStatus)}
                            <div class="network-notice">
                                <strong>Discovery:</strong>
                                <p>{discoveryProblem(serverStatus)}</p>
                            </div>
                        {/if}

                        <ol class="troubleshoot-list">
                            <li>Разрешите FileHop входящие <strong>TCP 7431</strong> и <strong>UDP 7433</strong> для профилей «Частная» и «Общедоступная». Приложение пытается создать правила при запуске, но без прав администратора их нужно добавить вручную.</li>
                            <li>Профиль сети «Общедоступная» сам по себе не блокирует FileHop. Переключать сеть на «Частную» не обязательно.</li>
                            <li>В гостевых, учебных и корпоративных Wi-Fi часто включена изоляция клиентов: устройства не видят друг друга. Используйте другую сеть, проводное подключение или точку доступа без изоляции.</li>
                            <li>Если автоматический выбор IP ошибается из-за VPN, укажите свой IP вручную в «Настройках». В изолированной сети ручной IP не поможет установить связь.</li>
                        </ol>

                        <details class="troubleshoot">
                            <summary>Какие интерфейсы использует FileHop?</summary>
                            {#if serverStatus?.discovery_interfaces?.length}
                                <ul>{#each serverStatus.discovery_interfaces as iface}<li>{iface}</li>{/each}</ul>
                            {:else}
                                <p>Подходящий LAN-интерфейс не найден.</p>
                            {/if}
                            <p>Текущий IP для QR и discovery: {serverStatus?.active_ip || localIp || 'не определён'}.</p>
                        </details>
                    </div>
                {:else}
                    <ul class="device-list">{#each devices as device (device.ip)}<li class="device-item" in:fly={{ y: 10, duration: 200 }}><div class="device-info"><div class="device-header"><span class="device-name">{device.name}</span><div class="status-dot" title="Устройство доступно"></div></div><span class="device-ip">{device.ip}</span></div><button class="btn-primary" on:click={() => sendFileToDevice(device.ip)} disabled={transferProgress.visible}><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 2L11 13"/><path d="M22 2L15 22 11 13 2 9z"/></svg>Отправить файл</button></li>{/each}</ul>
                {/if}
            </div>
        {:else if activeTab === 'qr'}
            <div class="panel center-panel" in:fade={{ duration: 200 }}>
                <h2>Мобильное подключение</h2>
                <div class="toggle-container">
                    <button class:active={qrMode === 'receive'} on:click={() => switchQrMode('receive')}><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>Получить с устройства</button>
                    <button class:active={qrMode === 'send'} on:click={() => switchQrMode('send')}><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>Отправить на устройство</button>
                </div>
                {#if qrMode === 'receive'}
                    {#if qrError}<div class="error-state" in:fade><p>{qrError}</p></div>
                    {:else if qrDataUrl}
                        <div class="qr-wrapper" in:fade={{ duration: 300 }}><div class="qr-container"><img src={qrDataUrl} alt="QR Code" /><div class="qr-scan-line"></div></div></div>
                        <div class="info-grid"><div class="info-item"><div class="code-row"><span class="label">Код доступа</span><button class="btn-secondary small-btn" on:click={rotateCode}>Обновить код</button></div><span class="value code">{qrCode}</span></div><details class="info-item ip-details"><summary class="label">Сетевой адрес</summary><span class="value">{localIp}:7431</span></details></div>
                    {:else}<div class="loading" in:fade><div class="spinner"></div><p>Генерация QR-кода...</p></div>{/if}
                {:else}
                    <div class="send-mode" class:drag-over={isDragging} in:fade={{ duration: 300 }}>
                        {#if sendQueue.length === 0}
                            <div class="send-placeholder"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg><p class="send-hint">Выберите один или несколько файлов или перетащите их в окно</p></div>
                            <button class="btn-primary large" on:click={() => selectFilesForSend()}><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/></svg>Выбрать файлы</button>
                        {:else}
                            <div class="send-queue">
                                <div class="send-queue-head">
                                    <h3>Очередь отправки</h3>
                                    <button class="btn-secondary small-btn" on:click={() => selectFilesForSend()}>Добавить файлы</button>
                                </div>
                                {#each sendQueue as item (item.id)}
                                    <div class="send-item" class:active={item.id === activeSendId}>
                                        <button class="send-item-main" on:click={() => selectSendItem(item.id)}>
                                            <span class="send-item-name">{item.name}</span>
                                            <span class="send-item-meta">
                                                <span class="send-item-state state-{item.state}">{sendItemStateLabel(item)}</span>
                                                {#if item.size > 0}<span>{formatSendSize(item.size)}</span>{/if}
                                            </span>
                                        </button>
                                        <div class="send-item-actions">
                                            <button class="btn-secondary small-btn" on:click={() => selectSendItem(item.id)} disabled={item.state === 'expired'}>Показать QR и ссылку</button>
                                            <button class="btn-secondary small-btn" on:click={() => copySendLink(item.url)} disabled={!item.url || item.state === 'expired'}>Копировать ссылку</button>
                                            <button class="btn-secondary small-btn" on:click={() => removeSendItem(item.id)}>Убрать</button>
                                        </div>
                                        {#if item.state === 'error' && item.error}<p class="send-item-error">{item.error}</p>{/if}
                                    </div>
                                {/each}
                            </div>

                            {#if activeSendItem}
                                <div class="file-selected" in:fly={{ y: 10, duration: 200 }}>
                                    <div class="file-icon"><svg width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg></div>
                                    <p class="file-name">{activeSendItem.name}</p>
                                    <p class="file-hint">
                                        {#if activeSendItem.state === 'preparing'}Ожидает подготовки...
                                        {:else if activeSendItem.state === 'ready'}Отсканируйте QR-код на другом устройстве, чтобы скачать файл
                                        {:else if activeSendItem.state === 'downloaded'}Файл скачан на устройстве. Ссылка действует до истечения срока.
                                        {:else if activeSendItem.state === 'expired'}Срок ссылки истёк. Добавьте файл заново, чтобы получить новую ссылку.
                                        {:else}Файл не подготовлен. Уберите его из очереди и добавьте снова.{/if}
                                    </p>
                                </div>
                                {#if activeSendItem.state === 'preparing'}
                                    <div class="loading"><div class="spinner"></div><p>Подготовка файла...</p></div>
                                {:else if activeSendItem.state === 'error'}
                                    <p class="status-message">{activeSendItem.error || 'Ошибка подготовки файла.'}</p>
                                {:else if activeSendItem.state === 'expired'}
                                    <p class="status-message">Ссылка больше не работает.</p>
                                {:else if sendUrl}
                                    {#if qrDataUrl}<div class="qr-container" in:fade={{ duration: 300 }}><img src={qrDataUrl} alt="QR Code" /></div>{/if}
                                    <div class="link-block">
                                        <label class="label" for="sendLink">Ссылка для скачивания</label>
                                        <div class="link-row">
                                            <input id="sendLink" class="link-field" type="text" readonly value={sendUrl} on:focus={(event) => event.currentTarget.select()} />
                                            <button class="btn-secondary copy-btn" on:click={() => copySendLink()}>Копировать</button>
                                        </div>
                                    </div>
                                {/if}
                            {/if}
                        {/if}
                        {#if sendStatus}<p class="status-message">{sendStatus}</p>{/if}
                    </div>
                {/if}
            </div>
                {:else if activeTab === 'clipboard'}
            <div class="panel" in:fade={{ duration: 200 }}>
                <h2>Буфер обмена</h2>
                {#if !settings}
                    <div class="loading"><div class="spinner"></div><p>Загрузка настроек...</p></div>
                {:else}
                    <div class="clipboard-head">
                        <p class="panel-hint" style="margin:0;">Только текст, локальная сеть без шифрования. Включайте только в доверенной сети.</p>
                        {#if settings.clipboard_sync_enabled}
                            <span class="clipboard-indicator on">Включён</span>
                        {:else}
                            <span class="clipboard-indicator">Выключен</span>
                        {/if}
                    </div>
                    <div class="notif-actions row" style="margin-top:1rem;">
                        {#if settings.clipboard_sync_enabled}
                            <button class="btn-secondary" on:click={disableClipboard} disabled={clipboardBusy}>Выключить</button>
                        {:else}
                            <button class="btn-primary" on:click={requestEnableClipboard} disabled={clipboardBusy}>Включить</button>
                        {/if}
                    </div>

                    {#if settings.clipboard_sync_enabled}
                        <div class="form-group" style="margin-top:1rem;">
                            <label for="clipboardText">Текст</label>
                            <textarea id="clipboardText" class="input-field" rows="4" bind:value={clipboardText} placeholder="Введите текст..."></textarea>
                        </div>
                        <div class="notif-actions row">
                            <button class="btn-primary" on:click={saveClipboardText} disabled={clipboardBusy || !clipboardText.trim()}>Сохранить в буфер</button>
                        </div>
                        <div class="form-group" style="margin-top:1rem;">
                            <label for="clipboardTarget">Устройство-получатель</label>
                            <select id="clipboardTarget" class="input-field" bind:value={clipboardTargetIp} disabled={clipboardBusy || devices.length === 0}>
                                {#if devices.length === 0}
                                    <option value="">Устройства не найдены</option>
                                {:else}
                                    <option value="">Выберите устройство</option>
                                    {#each devices as d (d.ip)}<option value={d.ip}>{d.name} ({d.ip})</option>{/each}
                                {/if}
                            </select>
                            {#if devices.length === 0}<span class="hint">Проверьте, что FileHop запущен на другом устройстве в этой сети.</span>{/if}
                        </div>
                        <button class="btn-secondary full-width" on:click={sendClipboardToDevice} disabled={clipboardBusy || !clipboardTargetIp || !clipboardText.trim()}>Отправить на устройство…</button>
                    {:else}
                        <div class="empty-state" in:fade={{ duration: 200 }}>
                            <div class="empty-icon"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="2" width="6" height="4" rx="1"/><path d="M9 4H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-3"/></svg></div>
                            <p class="empty-title">Буфер обмена выключен</p>
                            <p class="empty-subtitle">Включите буфер, чтобы сохранять текст и обмениваться им между устройствами в доверенной сети.</p>
                        </div>
                    {/if}

                    {#if clipboardStatus}<p class="status-message">{clipboardStatus}</p>{/if}

                    {#if pcClipboardRequests.length > 0}
                        <div class="clipboard-card">
                            <div class="clipboard-head">
                                <h3>Входящий текст</h3>
                                <span class="clipboard-indicator on">{pcClipboardRequests.length}</span>
                            </div>
                            <p class="panel-hint">Подтвердите получение текста от другого устройства.</p>
                            {#each pcClipboardRequests as req (req.id)}
                                <div class="clipboard-item" style="margin-top:0.75rem;">
                                    <div class="notif-meta">От: {req.sender_name || req.sender_ip} ({req.sender_ip}) · {req.size_bytes} Б</div>
                                    <textarea class="input-field clipboard-text" rows="4" readonly>{req.preview}</textarea>
                                    <div class="notif-actions row"><button class="btn-primary" on:click={() => respondPcClipboard(req.id, true)}>Принять</button><button class="btn-secondary" on:click={() => respondPcClipboard(req.id, false)}>Отклонить</button></div>
                                </div>
                            {/each}
                        </div>
                    {/if}

                    <div class="clipboard-card">
                        <div class="clipboard-head">
                            <h3>История буфера</h3>
                            <button class="btn-secondary small-btn" on:click={clearClipboardHistory} disabled={clipboardBusy || clipboardHistory.length === 0}>Очистить историю</button>
                        </div>
                        {#if !settings.clipboard_sync_enabled}
                            <p class="panel-hint">История недоступна, пока буфер выключен.</p>
                        {:else if clipboardHistory.length === 0}
                            <p class="panel-hint">История буфера пуста.</p>
                        {:else}
                            <div class="clipboard-history">
                                {#each clipboardHistory as item (item.id)}
                                    <div class="clipboard-item">
                                        <div class="notif-meta">{clipboardSourceLabel(item.source)} · {item.size_bytes} Б · {new Date(item.created_at * 1000).toLocaleTimeString()}</div>
                                        <textarea class="input-field clipboard-text" rows="3" readonly>{item.text}</textarea>
                                        <div class="notif-actions row"><button class="btn-secondary" on:click={() => copyClipboardItem(item.text)}>Копировать</button></div>
                                    </div>
                                {/each}
                            </div>
                        {/if}
                    </div>
                {/if}
            </div>
                {:else if activeTab === 'settings'}
            <div class="panel" in:fade={{ duration: 200 }}>
                <h2>Настройки</h2>
                <div class="form-group"><label for="themeSelect">Тема интерфейса</label><select id="themeSelect" bind:value={theme} class="input-field"><option value="system">Системная</option><option value="light">Светлая</option><option value="dark">Тёмная</option></select></div>
                <div class="form-group"><label for="manualIp">Ручной IP-адрес</label><input id="manualIp" type="text" bind:value={manualIp} placeholder="192.168.1.100" class="input-field" /><span class="hint">Используется для QR-адреса и привязки discovery-beacon. Оставьте пустым для автоматического выбора LAN-интерфейса. Не помогает обойти изоляцию клиентов.</span></div>
                <p class="auto-save-hint">Настройки сохраняются автоматически</p>

                <p class="panel-hint">Буфер обмена управляется на отдельной вкладке. <button class="btn-secondary small-btn" on:click={() => { activeTab = 'clipboard'; refreshClipboardHistory(); }}>Открыть буфер</button></p>

                <div class="settings-section">
                    <h3>Сеть и брандмауэр</h3>
                    <p class="panel-hint">Текущий IP для QR и discovery: <strong>{serverStatus?.active_ip || localIp || 'не определён'}</strong>.</p>
                    {#if serverStatus?.discovery_interfaces?.length}
                        <p class="panel-hint">Discovery отправляется через интерфейсы:</p>
                        <ul class="interface-list">{#each serverStatus.discovery_interfaces as iface}<li>{iface}</li>{/each}</ul>
                    {:else}
                        <p class="panel-hint">Подходящий LAN-интерфейс не найден. Проверьте сетевой адаптер.</p>
                    {/if}
                    <p class="panel-hint">Правила брандмауэра: {firewallStateLabel(serverStatus)}.</p>
                    {#if serverStatus?.firewall_message}<p class="panel-hint">{serverStatus.firewall_message}</p>{/if}
                    {#if serverStatus?.firewall_manual_command}
                        <pre class="manual-command">{serverStatus.firewall_manual_command}</pre>
                        <div class="row-actions"><button class="btn-secondary small-btn" on:click={copyFirewallCommands}>Копировать команды</button></div>
                    {/if}
                    <div class="row-actions"><button class="btn-secondary small-btn" on:click={refreshFirewallStatus}>Проверить правила</button></div>
                    {#if firewallCheckStatus}<p class="settings-error">{firewallCheckStatus}</p>{/if}
                </div>

                <div class="settings-section">
                    <h3>Поддержать проект</h3>
                    <p class="panel-hint">FileHop распространяется по лицензии MIT. Если приложение полезно, разработчика можно поддержать добровольно. Поддержка не влияет на функции приложения и не меняет модель угроз.</p>
                    <ul class="support-list">
                        {#each supportLinks as link (link.key)}
                            <li class="support-item">
                                <div class="support-info">
                                    <span class="support-name">{link.label}</span>
                                    <span class="support-url">{link.url}</span>
                                </div>
                                <div class="support-actions">
                                    <button class="btn-secondary small-btn" on:click={() => copySupportLink(link.url)}>Копировать</button>
                                    <button class="btn-primary small-btn" on:click={() => openExternalLink(link.key)}>Открыть</button>
                                </div>
                            </li>
                        {/each}
                    </ul>
                    {#if supportStatus}<p class="settings-error">{supportStatus}</p>{/if}
                    <p class="panel-hint">Ссылки открываются в браузере по умолчанию.</p>
                </div>

                <div class="settings-section">
                    <h3>О приложении</h3>
                    <dl class="about-grid">
                        <dt>Версия</dt>
                        <dd>{appVersion || '...'}</dd>
                        <dt>Лицензия</dt>
                        <dd>MIT</dd>
                        <dt>Платформа</dt>
                        <dd>Windows 10/11</dd>
                        <dt>Исходный код</dt>
                        <dd><button class="link-button" on:click={() => openExternalLink('repository')}>github.com/dsaakaner/FileHop</button></dd>
                    </dl>
                    <p class="panel-hint">Передача идёт по локальной сети без TLS. Буфер обмена выключен по умолчанию. Телеметрии нет.</p>
                </div>
            </div>
        {/if}
    </main>

    {#if activeIncoming}
        <div class="notification" in:fly={{ y: 20, duration: 300 }}>
            <div class="notif-header"><span class="notif-title">Входящий файл</span><span class="notif-size">{(activeIncoming.size / 1024 / 1024).toFixed(2)} МБ</span></div>
            <div class="notif-filename">{activeIncoming.filename}</div>
            {#if activeIncoming.sender_ip}<div class="notif-meta">Источник: {activeIncoming.source === 'pc' ? 'Компьютер' : 'Телефон'} ({activeIncoming.sender_ip})</div>{/if}
            {#if incomingQueue.length > 1}<div class="notif-meta">В очереди: {incomingQueue.length}</div>{/if}
            <div class="notif-actions">
                <button class="btn-primary full-width" on:click={handleSave} disabled={saveStatus !== ''}>{saveStatus || 'Сохранить как...'}</button>
                <button class="btn-secondary full-width" on:click={discardIncoming} disabled={saveStatus !== ''}>Отклонить</button>
            </div>
        </div>
    {/if}
    {#if clipboardWarningOpen}
    <div class="close-overlay" in:fade={{ duration: 120 }} out:fade={{ duration: 120 }}>
        <div class="close-dialog" role="dialog" aria-modal="true">
            <h3>Включить буфер обмена?</h3>
            <p class="close-text">Текст будет передаваться по локальной сети без шифрования. Включайте только в доверенной сети.</p>
            <div class="close-actions">
                <button class="btn-primary" on:click={confirmClipboardWarning} disabled={clipboardBusy}>Включить</button>
                <button class="btn-secondary" on:click={() => clipboardWarningOpen = false} disabled={clipboardBusy}>Отмена</button>
            </div>
        </div>
    </div>
{/if}

{#if closeDialogOpen}
    <div class="close-overlay" in:fade={{ duration: 120 }} out:fade={{ duration: 120 }}>
        <div class="close-dialog" role="dialog" aria-modal="true">
            <h3>Несохранённые файлы</h3>
            <p class="close-text">
                {#if closeDialogIncoming > 0}Несохранённые входящие файлы: {closeDialogIncoming}. {/if}
                {#if closeDialogPendingPc > 0}Ожидающие подтверждения передачи между компьютерами: {closeDialogPendingPc}. {/if}
                {#if closeDialogPendingPcClipboard > 0}Ожидающие подтверждения текста из буфера: {closeDialogPendingPcClipboard}. {/if}
                Выберите действие перед закрытием.
            </p>
            {#if closeDialogStatus}<p class="close-status">{closeDialogStatus}</p>{/if}
            <div class="close-actions">
                <button class="btn-primary" on:click={handleCloseSaveAll} disabled={closeDialogBusy}>Сохранить</button>
                <button class="btn-secondary" on:click={handleCloseDiscardAll} disabled={closeDialogBusy}>Не сохранять</button>
                <button class="btn-secondary" on:click={handleCloseCancel} disabled={closeDialogBusy}>Отмена</button>
            </div>
        </div>
    </div>
{/if}

{#each pcRequests as req (req.id)}
        <div class="notification pc-request" in:fly={{ y: 20, duration: 300 }}>
            <div class="notif-header"><span class="notif-title">Запрос на передачу</span><span class="notif-size">{(req.size / 1024 / 1024).toFixed(2)} МБ</span></div>
            <div class="notif-filename">{req.filename}</div>
            <div class="notif-meta">От: {req.sender_name || 'Неизвестный компьютер'} ({req.sender_ip})</div>
            <div class="notif-actions row">
                <button class="btn-primary" on:click={() => respondPcRequest(req.id, true)}>Принять</button>
                <button class="btn-secondary" on:click={() => respondPcRequest(req.id, false)}>Отклонить</button>
            </div>
        </div>
    {/each}
    {#if transferProgress.visible}<div class="transfer-progress" in:fly={{ y: 20, duration: 300 }}><div class="progress-header"><span>Отправка: {transferProgress.filename}</span><span>{transferProgress.percent}%</span></div><div class="progress-bar"><div class="progress-fill" style="width: {transferProgress.percent}%"></div></div><button class="btn-secondary full-width" on:click={cancelTransfer}>Отменить передачу</button></div>{/if}
    <div class="toast-container">{#each toasts as toast (toast.id)}<div class="toast toast-{toast.type}" in:fly={{ x: 100, duration: 300 }} out:fade={{ duration: 200 }}>{#if toast.type === 'success'}<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M22 11.08V12a10 10 0 1 1-5.93-9.14"/><polyline points="22 4 12 14.01 9 11.01"/></svg>{:else if toast.type === 'error'}<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="15" y1="9" x2="9" y2="15"/><line x1="9" y1="9" x2="15" y2="15"/></svg>{:else}<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>{/if}<span>{toast.message}</span></div>{/each}</div>
</div>

<style>
    :global(:root) {
        --transition-speed: 0.3s;
        --font-sans: 'Segoe UI Variable', 'Segoe UI', system-ui, -apple-system, sans-serif;
        --font-mono: 'Cascadia Code', 'Fira Code', Consolas, monospace;
    }
    :global(.theme-light) {
        color-scheme: light;
        --bg-app: #f8fafc;
        --bg-panel: #ffffff;
        --bg-panel-hover: #f1f5f9;
        --text-main: #0f172a;
        --text-muted: #5b6b82;
        --text-accent: #4f46e5;
        --success-text: #047857;
        --error-text: #b91c1c;
        --border-color: #e2e8f0;
        --primary: #6366f1;
        --primary-hover: #4f46e5;
        --primary-strong: #4338ca;
        --primary-glow: rgba(99, 102, 241, 0.4);
        --success: #10b981;
        --error: #ef4444;
        --shadow-sm: 0 1px 2px 0 rgb(0 0 0 / 0.05);
        --shadow-md: 0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1);
        --shadow-lg: 0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1);
    }
    :global(.theme-dark) {
        color-scheme: dark;
        --bg-app: #0f172a;
        --bg-panel: #1e293b;
        --bg-panel-hover: #334155;
        --text-main: #f8fafc;
        --text-muted: #a5b4c8;
        --text-accent: #a5b4fc;
        --success-text: #6ee7b7;
        --error-text: #fca5a5;
        --border-color: #334155;
        --primary: #6366f1;
        --primary-hover: #4f46e5;
        --primary-strong: #4f46e5;
        --primary-glow: rgba(99, 102, 241, 0.4);
        --success: #10b981;
        --error: #ef4444;
        --shadow-md: 0 4px 6px -1px rgb(0 0 0 / 0.3), 0 2px 4px -2px rgb(0 0 0 / 0.3);
        --shadow-lg: 0 10px 15px -3px rgb(0 0 0 / 0.5), 0 4px 6px -4px rgb(0 0 0 / 0.5);
    }
    :global(*, *::before, *::after) { box-sizing: border-box; }
    :global(html, body) { margin: 0; width: 100%; max-width: 100%; height: 100%; overflow-x: hidden; }
    :global(body) { background: var(--bg-app); color: var(--text-main); font-family: var(--font-sans); overflow-y: hidden; transition: background-color var(--transition-speed) ease, color var(--transition-speed) ease; }
    .app-layout { display: flex; height: 100vh; min-height: 0; width: 100%; max-width: 100%; overflow: hidden; background: var(--bg-app); transition: background-color var(--transition-speed) ease; }
    .sidebar { flex: 0 0 auto; width: 240px; background: var(--bg-panel); border-right: 1px solid var(--border-color); display: flex; flex-direction: column; padding: 1.5rem 0; transition: background-color var(--transition-speed) ease, border-color var(--transition-speed) ease; }
    .logo-section { padding: 0 1.5rem 1.5rem 1.5rem; border-bottom: 1px solid var(--border-color); margin-bottom: 1rem; display: flex; align-items: center; gap: 0.75rem; }
    .logo-icon { width: 36px; height: 36px; background: linear-gradient(135deg, var(--primary) 0%, #818cf8 100%); border-radius: 8px; display: flex; align-items: center; justify-content: center; color: white; box-shadow: var(--shadow-md); }
    .logo-section h1 { margin: 0; font-size: 1.25rem; font-weight: 700; color: var(--text-main); letter-spacing: -0.025em; }
    .nav-menu { display: flex; flex-direction: column; gap: 0.25rem; padding: 0 0.75rem; }
    .nav-menu button { display: flex; align-items: center; gap: 0.75rem; padding: 0.75rem 1rem; background: transparent; border: none; border-radius: 8px; color: var(--text-muted); font-size: 0.9rem; font-weight: 500; cursor: pointer; transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1); text-align: left; outline: none; }
    .nav-menu button:hover { background: var(--bg-panel-hover); color: var(--text-main); }
    .nav-menu button.active { background: var(--primary-strong); color: #ffffff; box-shadow: var(--shadow-md); }
    .main-content { flex: 1; min-width: 0; min-height: 0; padding: 2rem; overflow-y: auto; overflow-x: hidden; background: var(--bg-app); transition: background-color var(--transition-speed) ease; }
    .panel { background: var(--bg-panel); border: 1px solid var(--border-color); border-radius: 16px; padding: 2rem; max-width: 700px; width: 100%; margin: 0 auto; box-shadow: var(--shadow-md); transition: background-color var(--transition-speed) ease, border-color var(--transition-speed) ease, box-shadow var(--transition-speed) ease; overflow-wrap: anywhere; }
    .panel h2 { margin: 0 0 1.5rem 0; font-size: 1.5rem; font-weight: 700; color: var(--text-main); letter-spacing: -0.025em; }
    .panel h3 { color: var(--text-main); }
    .center-panel { display: flex; flex-direction: column; align-items: center; text-align: center; }
    .toggle-container { display: flex; gap: 0.5rem; margin-bottom: 2rem; background: var(--bg-app); padding: 0.375rem; border-radius: 12px; border: 1px solid var(--border-color); }
    .toggle-container button { display: flex; align-items: center; justify-content: center; gap: 0.5rem; flex: 1; padding: 0.75rem 1rem; background: transparent; border: none; border-radius: 8px; color: var(--text-muted); font-size: 0.9rem; font-weight: 500; cursor: pointer; transition: all 0.2s ease; outline: none; }
    .toggle-container button.active { background: var(--primary-strong); color: #ffffff; box-shadow: var(--shadow-md); }
    .qr-wrapper { margin-bottom: 2rem; }
    .qr-container { position: relative; display: inline-block; padding: 1rem; background: #ffffff; border-radius: 12px; border: 1px solid var(--border-color); box-shadow: var(--shadow-lg); overflow: hidden; transition: transform 0.3s cubic-bezier(0.34, 1.56, 0.64, 1); }
    .qr-container:hover { transform: scale(1.02); }
    .qr-container img { display: block; border-radius: 8px; }
    .qr-scan-line { position: absolute; left: 1rem; right: 1rem; height: 2px; background: linear-gradient(90deg, transparent, var(--primary), transparent); animation: scan 2s ease-in-out infinite; }
    @keyframes scan { 0%, 100% { top: 1rem; opacity: 0; } 10%, 90% { opacity: 1; } 50% { top: calc(100% - 1rem); } }
    .info-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 1rem; width: 100%; max-width: 400px; }
    .info-item { display: flex; flex-direction: column; gap: 0.5rem; padding: 1rem; background: var(--bg-app); border-radius: 8px; border: 1px solid var(--border-color); }
    .ip-details summary { cursor: pointer; list-style: none; display: flex; align-items: center; gap: 0.5rem; }
    .ip-details summary::after { content: '▼'; font-size: 0.7rem; margin-left: auto; transition: transform 0.2s; }
    .ip-details[open] summary::after { transform: rotate(180deg); }
    .ip-details summary::-webkit-details-marker { display: none; }
    .label { font-size: 0.75rem; color: var(--text-muted); text-transform: uppercase; letter-spacing: 0.05em; font-weight: 600; }
    .value { font-size: 1.1rem; font-weight: 600; font-family: var(--font-mono); color: var(--text-main); }
    .value.code { letter-spacing: 0.25rem; color: var(--text-accent); font-size: 1.5rem; }
    .empty-state, .error-state, .loading { text-align: center; padding: 3rem 1rem; color: var(--text-muted); }
    .empty-icon { margin-bottom: 1rem; opacity: 0.5; }
    .empty-title { font-size: 1.1rem; font-weight: 600; color: var(--text-main); margin: 0 0 0.5rem 0; }
    .empty-subtitle { font-size: 0.9rem; margin: 0 0 1.5rem 0; color: var(--text-muted); }
    .loading p { color: var(--text-muted); }
    .error-state, .error-state p { color: var(--error-text); }
    .troubleshoot { margin-top: 1.5rem; text-align: left; background: var(--bg-app); border: 1px solid var(--border-color); border-radius: 8px; padding: 1rem; }
    .troubleshoot summary { cursor: pointer; font-weight: 600; color: var(--text-main); }
    .troubleshoot ul { margin: 0.75rem 0 0 1.5rem; padding: 0; font-size: 0.875rem; color: var(--text-muted); }
    .troubleshoot li { margin-bottom: 0.5rem; color: var(--text-muted); }
    .troubleshoot p { margin: 0.75rem 0 0 0; font-size: 0.875rem; color: var(--text-muted); }
    .network-notice { margin: 0 0 1rem 0; padding: 0.85rem 1rem; text-align: left; background: var(--bg-app); border: 1px solid var(--border-color); border-left: 3px solid var(--primary); border-radius: 8px; color: var(--text-main); font-size: 0.875rem; line-height: 1.5; }
    .network-notice p { margin: 0.4rem 0 0 0; color: var(--text-muted); overflow-wrap: anywhere; }
    .network-notice strong { color: var(--text-main); }
    .troubleshoot-list { margin: 0 0 1rem 0; padding-left: 1.25rem; text-align: left; color: var(--text-muted); font-size: 0.875rem; line-height: 1.5; }
    .troubleshoot-list li { margin-bottom: 0.6rem; }
    .troubleshoot-list strong { color: var(--text-main); }
    .manual-command { margin: 0.6rem 0 0 0; padding: 0.6rem; max-height: 12rem; overflow: auto; white-space: pre-wrap; word-break: break-all; font-family: var(--font-mono); font-size: 0.75rem; text-align: left; color: var(--text-main); background: var(--bg-app); border: 1px solid var(--border-color); border-radius: 6px; }
    .row-actions { display: flex; flex-wrap: wrap; gap: 0.5rem; margin-top: 0.6rem; }
    .interface-list { margin: 0 0 0.5rem 0; padding-left: 1.25rem; color: var(--text-muted); font-size: 0.85rem; }
    .interface-list li { margin-bottom: 0.25rem; }
    .send-mode { width: 100%; max-width: 520px; transition: all 0.2s; border: 2px dashed var(--border-color); border-radius: 16px; padding: 2rem; display: flex; flex-direction: column; align-items: center; }
    .send-mode.drag-over { border-color: var(--primary); background: rgba(99, 102, 241, 0.05); transform: scale(1.02); }
    .send-placeholder { display: flex; flex-direction: column; align-items: center; gap: 1rem; margin-bottom: 1.5rem; }
    .send-placeholder svg { opacity: 0.6; }
    .send-hint { color: var(--text-muted); font-size: 1rem; margin: 0; }
    .send-queue { width: 100%; display: flex; flex-direction: column; gap: 0.6rem; margin-bottom: 1.25rem; }
    .send-queue-head { display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; }
    .send-queue-head h3 { margin: 0; font-size: 1rem; color: var(--text-main); }
    .send-item { border: 1px solid var(--border-color); border-radius: 10px; padding: 0.7rem 0.8rem; background: var(--bg-app); text-align: left; color: var(--text-main); }
    .send-item.active { border-color: var(--primary); box-shadow: 0 0 0 1px var(--primary-glow); }
    .send-item-main { display: flex; flex-direction: column; align-items: flex-start; gap: 0.25rem; width: 100%; background: none; border: none; padding: 0; cursor: pointer; text-align: left; color: var(--text-main); }
    .send-item-name { font-weight: 600; color: var(--text-main); overflow-wrap: anywhere; word-break: break-word; }
    .send-item-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; font-size: 0.78rem; color: var(--text-muted); }
    .send-item-state { display: inline-flex; align-items: center; padding: 0.12rem 0.5rem; border-radius: 999px; border: 1px solid var(--border-color); background: var(--bg-panel); color: var(--text-main); }
    .send-item-state::before { content: ''; width: 6px; height: 6px; border-radius: 50%; background: var(--text-muted); display: inline-block; margin-right: 0.35rem; }
    .state-ready::before, .state-downloaded::before { background: var(--success); }
    .state-expired::before, .state-error::before { background: var(--error); }
    .send-item-actions { display: flex; flex-wrap: wrap; gap: 0.4rem; margin-top: 0.55rem; }
    .send-item-error { margin: 0.5rem 0 0; font-size: 0.78rem; color: var(--error-text); overflow-wrap: anywhere; }
    .file-selected { margin-bottom: 1.5rem; display: flex; flex-direction: column; align-items: center; gap: 0.5rem; }
    .file-icon { color: var(--text-accent); margin-bottom: 0.5rem; }
    .file-name { font-size: 1.1rem; font-weight: 600; color: var(--text-main); margin: 0; overflow-wrap: anywhere; word-break: break-word; }
    .file-hint { color: var(--text-muted); font-size: 0.875rem; margin: 0; }
    .status-message { margin-top: 1rem; color: var(--text-accent); font-weight: 500; }
    .link-block { width: 100%; margin: 1.5rem 0 1rem; text-align: left; }
    .link-row { display: flex; gap: 0.5rem; margin-top: 0.5rem; }
    .link-field { flex: 1; min-width: 0; width: 100%; padding: 0.6rem 0.75rem; background: var(--bg-app); border: 1px solid var(--border-color); border-radius: 8px; color: var(--text-main); font-size: 0.8rem; font-family: var(--font-mono); box-sizing: border-box; overflow-wrap: anywhere; }
    .copy-btn { padding: 0.6rem 1rem; white-space: nowrap; }
    .device-list { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 0.75rem; }
    .device-item { display: flex; justify-content: space-between; align-items: center; padding: 1rem 1.25rem; background: var(--bg-app); border: 1px solid var(--border-color); border-radius: 8px; transition: all 0.2s ease; }
    .device-item:hover { border-color: var(--primary); box-shadow: var(--shadow-sm); }
    .device-info { display: flex; flex-direction: column; }
    .device-header { display: flex; align-items: center; gap: 0.5rem; margin-bottom: 0.25rem; }
    .device-name { font-weight: 600; color: var(--text-main); overflow-wrap: anywhere; word-break: break-word; }
    .device-ip { font-size: 0.85rem; color: var(--text-muted); font-family: var(--font-mono); overflow-wrap: anywhere; }
    .status-dot { width: 8px; height: 8px; background: var(--success); border-radius: 50%; position: relative; }
    .status-dot::after { content: ''; position: absolute; top: 0; left: 0; width: 100%; height: 100%; border-radius: 50%; background: var(--success); animation: pulse 2s infinite; }
    @keyframes pulse { 0% { transform: scale(1); opacity: 0.8; } 100% { transform: scale(3); opacity: 0; } }
    .form-group { margin-bottom: 1.5rem; }
    .form-group label { display: block; margin-bottom: 0.5rem; font-weight: 500; color: var(--text-main); font-size: 0.9rem; }
    .input-field { width: 100%; padding: 0.75rem 1rem; background: var(--bg-app); border: 1px solid var(--border-color); border-radius: 8px; color: var(--text-main); font-size: 0.9rem; font-family: var(--font-sans); box-sizing: border-box; transition: all 0.2s ease; outline: none; }
    .input-field::placeholder { color: var(--text-muted); opacity: 1; }
    .input-field option { background: var(--bg-panel); color: var(--text-main); }
    .input-field:disabled { color: var(--text-muted); cursor: not-allowed; }
    .input-field:focus { border-color: var(--primary); box-shadow: 0 0 0 3px var(--primary-glow); }
    .form-group .hint, .auto-save-hint { display: flex; align-items: center; gap: 0.5rem; margin-top: 0.5rem; font-size: 0.85rem; color: var(--text-muted); font-style: italic; }
    .btn-primary { display: inline-flex; align-items: center; justify-content: center; gap: 0.5rem; padding: 0.75rem 1.5rem; font-family: var(--font-sans); font-weight: 500; font-size: 0.9rem; color: #ffffff; background: var(--primary-strong); border: none; border-radius: 8px; cursor: pointer; box-shadow: var(--shadow-sm); transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1); position: relative; overflow: hidden; outline: none; }
    .btn-primary:hover:not(:disabled) { transform: translateY(-1px); box-shadow: var(--shadow-md), 0 0 15px var(--primary-glow); filter: brightness(1.05); }
    .btn-primary:active:not(:disabled) { transform: translateY(1px) scale(0.98); }
    .btn-primary:disabled { opacity: 0.5; cursor: not-allowed; }
    .btn-primary.large { padding: 1rem 2rem; font-size: 1rem; }
    .btn-secondary { display: inline-flex; align-items: center; gap: 0.5rem; background: var(--bg-app); color: var(--text-main); border: 1px solid var(--border-color); padding: 0.75rem 1.5rem; border-radius: 8px; font-weight: 500; font-size: 0.9rem; cursor: pointer; transition: all 0.2s ease; outline: none; }
    .btn-secondary:hover:not(:disabled) { background: var(--bg-panel-hover); border-color: var(--primary); }
    .btn-secondary:disabled { opacity: 0.6; cursor: not-allowed; }
    .full-width { width: 100%; margin-top: 0.75rem; }
    .notification { position: fixed; bottom: 2rem; right: 2rem; width: min(320px, calc(100vw - 2rem)); background: var(--bg-panel); border: 1px solid var(--border-color); border-left: 4px solid var(--primary); border-radius: 12px; padding: 1.25rem; box-shadow: var(--shadow-lg); z-index: 100; }
    .notif-header { display: flex; justify-content: space-between; margin-bottom: 0.5rem; }
    .notif-title { font-weight: 600; color: var(--text-main); }
    .notif-size { font-size: 0.85rem; color: var(--text-muted); }
    .notif-filename { font-size: 0.9rem; color: var(--text-muted); overflow-wrap: anywhere; word-break: break-word; margin-bottom: 0.5rem; }
    .notif-meta { font-size: 0.8rem; color: var(--text-muted); margin-bottom: 0.5rem; }
    .notif-actions { display: flex; flex-direction: column; gap: 0.5rem; }
    .notif-actions.row { flex-direction: row; }
    .notif-actions.row button { flex: 1; }
    .pc-request { bottom: 2rem; left: 2rem; right: auto; border-left-color: #f59e0b; width: min(320px, calc(100vw - 2rem)); }
    .close-overlay { position: fixed; inset: 0; background: rgba(15, 23, 42, 0.45); display: flex; align-items: center; justify-content: center; padding: 1rem; z-index: 1200; }
    .close-dialog { width: min(560px, 100%); background: var(--bg-panel); border: 1px solid var(--border-color); border-radius: 16px; padding: 1.5rem; box-shadow: var(--shadow-lg); }
    .close-dialog h3 { margin: 0 0 0.75rem 0; font-size: 1.25rem; color: var(--text-main); }
    .close-text { margin: 0 0 1rem 0; color: var(--text-muted); line-height: 1.5; overflow-wrap: anywhere; }
    .close-status { margin: 0 0 1rem 0; font-size: 0.9rem; color: var(--text-main); overflow-wrap: anywhere; }
    .close-actions { display: flex; gap: 0.75rem; flex-wrap: wrap; }
    .close-actions button { flex: 1 1 140px; }
    .clipboard-card { margin-top: 1.5rem; padding-top: 1.25rem; border-top: 1px solid var(--border-color); }
    .panel-hint { margin-top: 1rem; font-size: 0.85rem; color: var(--text-muted); line-height: 1.5; }
    .clipboard-head { display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; margin-bottom: 0.5rem; }
    .clipboard-head h3 { margin: 0; font-size: 1.1rem; color: var(--text-main); }
    .clipboard-indicator { font-size: 0.75rem; padding: 0.2rem 0.55rem; border-radius: 999px; background: var(--bg-panel-hover); color: var(--text-muted); border: 1px solid var(--border-color); }
    .clipboard-indicator.on { color: var(--success-text); border-color: rgba(16,185,129,0.35); }
    .clipboard-history { margin-top: 1rem; display: flex; flex-direction: column; gap: 0.75rem; }
    .clipboard-item { padding: 0.75rem; border: 1px solid var(--border-color); border-radius: 10px; background: var(--bg-app); }
    .clipboard-text { width: 100%; resize: vertical; font-family: var(--font-mono); font-size: 0.85rem; }
    .code-row { display: flex; justify-content: space-between; align-items: center; gap: 0.5rem; width: 100%; }
    .small-btn { padding: 0.35rem 0.6rem; font-size: 0.75rem; }
    .settings-error { margin-top: 0.5rem; color: var(--error-text); font-size: 0.85rem; }
    .settings-section { margin-top: 2rem; padding-top: 1.5rem; border-top: 1px solid var(--border-color); }
    .settings-section h3 { margin: 0 0 0.5rem 0; font-size: 1.1rem; font-weight: 600; color: var(--text-main); }
    .support-list { list-style: none; margin: 1rem 0 0; padding: 0; display: flex; flex-direction: column; gap: 0.6rem; }
    .support-item { display: flex; align-items: center; justify-content: space-between; gap: 1rem; padding: 0.75rem; border: 1px solid var(--border-color); border-radius: 10px; background: var(--bg-app); }
    .support-info { display: flex; flex-direction: column; gap: 0.2rem; min-width: 0; }
    .support-name { font-weight: 600; color: var(--text-main); }
    .support-url { font-size: 0.78rem; color: var(--text-muted); font-family: var(--font-mono); overflow-wrap: anywhere; }
    .support-actions { display: flex; gap: 0.4rem; flex: 0 0 auto; }
    .about-grid { display: grid; grid-template-columns: max-content 1fr; gap: 0.5rem 1rem; margin: 1rem 0 0; font-size: 0.9rem; }
    .about-grid dt { color: var(--text-muted); }
    .about-grid dd { margin: 0; color: var(--text-main); overflow-wrap: anywhere; }
    .link-button { background: none; border: none; padding: 0; color: var(--text-accent); font: inherit; font-weight: 600; cursor: pointer; text-align: left; overflow-wrap: anywhere; }
    .link-button:hover { text-decoration: underline; }
    .link-button:focus-visible { outline: 2px solid var(--primary); outline-offset: 2px; border-radius: 4px; }
    .spinner { width: 32px; height: 32px; border: 3px solid var(--border-color); border-top-color: var(--primary); border-radius: 50%; animation: spin 0.8s linear infinite; margin: 0 auto 1rem; }
    @keyframes spin { to { transform: rotate(360deg); } }
    .transfer-progress { position: fixed; bottom: 2rem; right: 2rem; width: min(320px, calc(100vw - 2rem)); background: var(--bg-panel); border: 1px solid var(--border-color); border-left: 4px solid var(--primary); border-radius: 12px; padding: 1.25rem; box-shadow: var(--shadow-lg); z-index: 100; }
    .progress-header { display: flex; justify-content: space-between; margin-bottom: 0.75rem; font-size: 0.9rem; font-weight: 500; color: var(--text-main); }
    .progress-bar { width: 100%; height: 8px; background: var(--bg-app); border-radius: 8px; overflow: hidden; }
    .progress-fill { height: 100%; background: linear-gradient(90deg, var(--primary), var(--primary-hover)); transition: width 0.3s ease; border-radius: 8px; }
    .toast-container { position: fixed; top: 2rem; right: 2rem; display: flex; flex-direction: column; gap: 0.75rem; z-index: 1000; pointer-events: none; }
    .toast { display: flex; align-items: center; gap: 0.75rem; padding: 0.875rem 1.25rem; background: var(--bg-panel); border: 1px solid var(--border-color); border-radius: 8px; box-shadow: var(--shadow-lg); font-size: 0.9rem; font-weight: 500; color: var(--text-main); pointer-events: auto; min-width: min(250px, calc(100vw - 2rem)); max-width: calc(100vw - 2rem); overflow-wrap: anywhere; }
    .toast-success { border-left: 4px solid var(--success); color: var(--success-text); }
    .toast-error { border-left: 4px solid var(--error); color: var(--error-text); }
    .toast-info { border-left: 4px solid var(--primary); color: var(--text-accent); }

    @media (max-width: 900px) {
        .app-layout { flex-direction: column; height: 100vh; min-height: 0; }
        .sidebar { flex: 0 0 auto; width: 100%; border-right: none; border-bottom: 1px solid var(--border-color); padding: 1rem 0; }
        .nav-menu { flex-direction: row; flex-wrap: wrap; }
        .nav-menu button { flex: 1 1 140px; justify-content: center; }
        .main-content { overflow-y: auto; min-height: 0; padding: 1rem; }
        .notification, .transfer-progress { left: 1rem; right: 1rem; width: auto; max-width: none; }
        .pc-request { left: 1rem; right: 1rem; }
    }
    @media (max-width: 560px) {
        .info-grid { grid-template-columns: 1fr; }
        .link-row { flex-direction: column; }
        .toggle-container { flex-direction: column; width: 100%; }
        .toggle-container button { width: 100%; }
        .support-item { flex-direction: column; align-items: stretch; }
        .support-actions { justify-content: flex-end; }
    }
</style>