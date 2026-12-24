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
  imported?: boolean;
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
export const REMOTE_RECENT_HOSTS_STORAGE_KEY = "sigpilot.remote.recentHosts";

export interface RecentRemoteHost {
  origin: string;
  label: string;
  lastUsedMs: number;
}

export function readRecentRemoteHosts(): RecentRemoteHost[] {
  try {
    const raw = window.localStorage.getItem(REMOTE_RECENT_HOSTS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((item): item is RecentRemoteHost =>
        Boolean(item && typeof item.origin === "string" && typeof item.label === "string"))
      .sort((a, b) => (b.lastUsedMs ?? 0) - (a.lastUsedMs ?? 0))
      .slice(0, 8);
  } catch {
    return [];
  }
}

export function saveRecentRemoteHost(origin: string, label?: string): RecentRemoteHost[] {
  const normalized = origin.trim().replace(/\/+$/, "");
  if (!normalized) return readRecentRemoteHosts();
  const resolvedLabel = (label ?? normalized.replace(/^https?:\/\//, "")).trim() || normalized;
  const next: RecentRemoteHost[] = [
    { origin: normalized, label: resolvedLabel, lastUsedMs: Date.now() },
    ...readRecentRemoteHosts().filter((item) => item.origin !== normalized),
  ].slice(0, 8);
  try {
    window.localStorage.setItem(REMOTE_RECENT_HOSTS_STORAGE_KEY, JSON.stringify(next));
  } catch {}
  return next;
}

export function removeRecentRemoteHost(origin: string): RecentRemoteHost[] {
  const next = readRecentRemoteHosts().filter((item) => item.origin !== origin);
  try {
    window.localStorage.setItem(REMOTE_RECENT_HOSTS_STORAGE_KEY, JSON.stringify(next));
  } catch {}
  return next;
}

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

export interface RemoteTransport {
  request(
    path: string,
    body?: unknown,
    signal?: AbortSignal,
    raw?: boolean,
  ): Promise<Response>;
}

export interface DesktopRemoteHostHandle {
  host_id: string;
  origin: string;
  host_label: string;
}

interface RemoteProxyResponsePayload {
  status: number;
  content_type: string;
  body_base64: string;
}

function bytesToBase64(bytes: Uint8Array): string {
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

function base64ToBytes(encoded: string): Uint8Array<ArrayBuffer> {
  const binary = atob(encoded);
  const bytes = new Uint8Array(new ArrayBuffer(binary.length));
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

async function encodeRequestBody(body: unknown, raw: boolean): Promise<{ bodyBase64: string; contentType: string }> {
  if (raw) {
    if (body instanceof Blob) {
      return {
        bodyBase64: bytesToBase64(new Uint8Array(await body.arrayBuffer())),
        contentType: "application/octet-stream",
      };
    }
    if (body instanceof ArrayBuffer) {
      return {
        bodyBase64: bytesToBase64(new Uint8Array(body)),
        contentType: "application/octet-stream",
      };
    }
    if (body instanceof Uint8Array) {
      return {
        bodyBase64: bytesToBase64(body),
        contentType: "application/octet-stream",
      };
    }
  }
  const encoded = new TextEncoder().encode(JSON.stringify(body));
  return {
    bodyBase64: bytesToBase64(encoded),
    contentType: "application/json",
  };
}

function makeAbortError(): Error {
  if (typeof DOMException !== "undefined") {
    return new DOMException("The operation was aborted.", "AbortError");
  }
  const err = new Error("The operation was aborted.");
  err.name = "AbortError";
  return err;
}

export function createDesktopRemoteTransport(hostId: string): RemoteTransport {
  return {
    async request(path: string, body?: unknown, signal?: AbortSignal, raw = false): Promise<Response> {
      if (signal?.aborted) throw makeAbortError();
      const method = body === undefined ? "GET" : "POST";
      const encoded = body === undefined ? null : await encodeRequestBody(body, raw);
      if (signal?.aborted) throw makeAbortError();
      const pending = invoke<RemoteProxyResponsePayload>("remote_client_request", {
        hostId,
        method,
        path,
        bodyBase64: encoded?.bodyBase64 ?? null,
        contentType: encoded?.contentType ?? null,
      });
      const proxy = signal
        ? await new Promise<RemoteProxyResponsePayload>((resolve, reject) => {
            const onAbort = () => reject(makeAbortError());
            signal.addEventListener("abort", onAbort, { once: true });
            pending.then(
              (value) => {
                signal.removeEventListener("abort", onAbort);
                resolve(value);
              },
              (err) => {
                signal.removeEventListener("abort", onAbort);
                reject(err);
              },
            );
          })
        : await pending;
      const bytes = base64ToBytes(proxy.body_base64);
      const response = new Response(bytes, {
        status: proxy.status,
        headers: { "Content-Type": proxy.content_type || "application/octet-stream" },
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
    },
  };
}

export async function remoteJsonWithTransport<T>(
  transport: RemoteTransport,
  path: string,
  body?: unknown,
  signal?: AbortSignal,
): Promise<T> {
  return (await transport.request(path, body, signal)).json();
}

export const openDesktopRemoteHost = (url: string) =>
  invoke<DesktopRemoteHostHandle>("remote_client_open", { url });
export const closeDesktopRemoteHost = (hostId: string) =>
  invoke<void>("remote_client_close", { hostId });
export const openDesktopRemoteWindow = (url: string) =>
  invoke<string>("open_remote_window", { url });
export const writeDesktopBinaryFile = (path: string, bytes: Uint8Array) =>
  invoke<void>("write_binary_file", { path, dataBase64: bytesToBase64(bytes) });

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

export const browserRemoteTransport: RemoteTransport = {
  request: remoteRequest,
};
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
