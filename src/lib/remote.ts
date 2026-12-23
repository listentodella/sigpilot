import { invoke } from "@tauri-apps/api/core";
import type { CaptureMetadata, CaptureSettings, CaptureSummary, DeviceInfo, HardwareCaptureCapabilities } from "./api";
import type { CaptureRef, WorkbenchSnapshot } from "./workbench";

export type RemoteShareMode = "protected" | "public_view";

export interface RemoteSettings {
  port: number;
  listen_on_lan: boolean;
  public_url: string;
  extra_public_urls?: string[];
  share_mode: RemoteShareMode;
  can_edit: boolean;
  can_capture: boolean;
}
export interface RemoteClient {
  id: string;
  name: string;
  online?: boolean;
}
export interface RemoteSessionController {
  id: string;
  name: string;
}
export interface RemoteControlRequest {
  requester_id: string;
  requester_name: string;
  requested_at_ms: number;
}
export interface RemoteSessionControlSummary {
  session_id: string;
  controller_id: string | null;
  controller_name: string | null;
  pending_request: RemoteControlRequest | null;
}
export interface RemoteHardwareLock {
  device_id: string;
  job_id: string;
  session_id: string;
  client_id: string;
  client_name: string;
}
export interface RemoteConnection {
  client: RemoteClient;
  share_mode: RemoteShareMode;
  can_edit: boolean;
  can_capture: boolean;
}
export type RemoteConnectionProbe = RemoteConnection | { client: null; share_mode: "public_view" };

export interface RemoteStatus {
  enabled: boolean;
  settings: RemoteSettings;
  access_code: string | null;
  clients: RemoteClient[];
  session_controls?: RemoteSessionControlSummary[];
}
export interface RemoteSetup {
  status: RemoteStatus;
  suggested_lan_url: string | null;
  suggested_lan_urls?: string[];
}
export interface RemoteSession {
  id: string;
  capture: CaptureRef;
  metadata: CaptureMetadata;
  bytes: number;
  finalized: boolean;
  owned: boolean;
  remote_session?: boolean;
  controlled_by_me?: boolean;
  controller?: RemoteSessionController | null;
  pending_control_request?: RemoteControlRequest | null;
}
export interface RemoteJob {
  id: string;
  session_id: string;
  settings?: CaptureSettings;
  state: string;
  error: string | null;
  summary: CaptureSummary | null;
  owned: boolean;
}
export interface RemoteSessions {
  sessions: RemoteSession[];
  captures: RemoteJob[];
  clients?: RemoteClient[];
  hardware_busy?: RemoteHardwareLock[];
}

export const REMOTE_DISPLAY_NAME_STORAGE_KEY = "sigpilot.remote.displayName";

export function readSavedRemoteDisplayName(): string {
  try {
    return window.localStorage.getItem(REMOTE_DISPLAY_NAME_STORAGE_KEY)?.trim() ?? "";
  } catch {
    return "";
  }
}

export function saveRemoteDisplayName(name: string): void {
  try {
    const trimmed = name.trim();
    if (trimmed) window.localStorage.setItem(REMOTE_DISPLAY_NAME_STORAGE_KEY, trimmed);
    else window.localStorage.removeItem(REMOTE_DISPLAY_NAME_STORAGE_KEY);
  } catch {}
}
export class RemoteError extends Error {
  status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

export async function remoteRequest(
  path: string,
  body?: unknown,
  signal?: AbortSignal,
  raw = false,
): Promise<Response> {
  const response = await fetch(`/api/v1${path}`, {
    method: body === undefined ? "GET" : "POST",
    credentials: "same-origin",
    signal,
    headers:
      body === undefined
        ? {}
        : {
            "x-sigpilot-remote": "1",
            "Content-Type": raw
              ? "application/octet-stream"
              : "application/json",
          },
    body:
      body === undefined
        ? undefined
        : raw
          ? (body as Blob)
          : JSON.stringify(body),
  });
  if (!response.ok) {
    const error = await response
      .json()
      .catch(() => ({ error: `HTTP ${response.status}` }));
    throw new RemoteError(
      response.status,
      error.error ?? `HTTP ${response.status}`,
    );
  }
  return response;
}
export async function remoteJson<T>(
  path: string,
  body?: unknown,
  signal?: AbortSignal,
): Promise<T> {
  return (await remoteRequest(path, body, signal)).json();
}
export const sessionPath = (id: string, suffix: string) =>
  `/sessions/${encodeURIComponent(id)}/${suffix}`;
export const readRemoteSnapshot = (id: string, signal?: AbortSignal) =>
  remoteJson<WorkbenchSnapshot>(sessionPath(id, "snapshot"), undefined, signal);
// randomUUID requires a secure context; LAN HTTP still provides getRandomValues.
export function remoteId(): string {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) =>
    b.toString(16).padStart(2, "0"),
  ).join("");
}
export const remoteDevices = () => remoteJson<DeviceInfo[]>("/devices");
export const remoteCapabilities = (id: string) =>
  remoteJson<HardwareCaptureCapabilities>(
    `/devices/${encodeURIComponent(id)}/capabilities`,
  );
export const readRemoteSetup = () => invoke<RemoteSetup>("remote_setup");
export const configureRemote = (enabled: boolean, settings: RemoteSettings) =>
  invoke<RemoteStatus>("configure_remote", { enabled, settings });
export const revokeRemoteClient = (clientId: string) =>
  invoke<void>("revoke_remote_client", { clientId });
export const transferRemoteSessionControl = (sessionId: string, targetClientId: string | null) =>
  invoke<RemoteStatus>("transfer_remote_session_control", { sessionId, targetClientId });
