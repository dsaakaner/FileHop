export interface DeviceInfo {
  name: string;
  ip: string;
  last_seen: number;
}

export interface AppSettings {
  theme: 'system' | 'light' | 'dark';
  manual_ip: string;
  clipboard_sync_enabled: boolean;
  clipboard_warning_ack: boolean;
}

export interface FileReceivedPayload {
  id: string;
  filename: string;
  temp_path: string;
  size: number;
  source: string;
  sender_ip: string | null;
}

export interface IncomingTransferRequest {
  id: string;
  filename: string;
  size: number;
  sender_ip: string;
  sender_name: string | null;
}

export interface ServerStatus {
  http_ok: boolean;
  http_error: string | null;
  discovery_sender_ok: boolean;
  discovery_sender_error: string | null;
  discovery_receiver_ok: boolean;
  discovery_receiver_error: string | null;
  active_ip: string;
  discovery_interfaces: string[];
  firewall_ok: boolean;
  firewall_state: 'ok' | 'missing' | 'partial' | 'needs_admin' | 'unknown' | string;
  firewall_message: string | null;
  firewall_manual_command: string | null;
}

export interface StatusResponse {
  status: string;
  local_ip: string;
}

export interface TransferProgressPayload {
  percent: number;
  sent?: number;
  total?: number;
}

export interface TransferCompletePayload {
  status: 'success' | 'error' | 'ok';
  message?: string;
}

export interface CloseRequestedPayload {
  incomingCount: number;
  pendingPcCount: number;
  pendingPcClipboardCount?: number;
}

export interface CloseGuardState {
  has_unsaved: boolean;
  incoming_count: number;
  pending_pc_count: number;
  pending_pc_clipboard_count: number;
}

export interface ClipboardItem {
  id: string;
  text: string;
  source: string;
  created_at: number;
  size_bytes: number;
}

export interface ClipboardPcIncomingRequest {
  id: string;
  sender_ip: string;
  sender_name: string | null;
  size_bytes: number;
  preview: string;
}

export interface DownloadTokenStatus {
  token: string;
  filename: string;
  size: number;
  createdAt: number;
  downloaded: boolean;
}
