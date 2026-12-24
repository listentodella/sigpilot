import type {
  AnalyzerDecodeBatchRequest, AnalyzerDecodeFrameSliceRequest, AnalyzerDecodeFrameSliceResult,
  AnalyzerFrameTableRequest, AnalyzerFrameTableWindow, CaptureCallbacks, CaptureMemoryUsage, CaptureMetadata, CaptureProgress,
  CaptureSettings, CaptureSummary, CaptureTriggerMetadata, DemoAnalyzerSettings, DeviceInfo,
  GraphFrameRequest, HardwareCaptureCapabilities, HlaExtensionMetadata, OpenCaptureResult, PwmConfiguration, PwmSettings,
  SaleaeAnalyzerMetadata, SaleaeSessionMetadata, SessionView, SigrokDecoderCatalog,
  SigrokDecoderCatalogItem, TrimCaptureRequest, ViewIntent, ViewLimits,
} from "./api";
import type { UiExtensionPackage } from "./extensions";
import type { CapturePresentation, PresentationStatus } from "./presentation";
import type { ProtocolTriggerConfig } from "./protocolTrigger";
import {
  browserRemoteTransport,
  closeDesktopRemoteHost,
  RemoteError,
  remoteId,
  saveRemoteDisplayName,
  sessionPath,
  writeDesktopBinaryFile,
  type RemoteClient,
  type RemoteConnection,
  type RemoteControlRequest,
  type RemoteHardwareLock,
  type RemoteJob,
  type RemoteSessionController,
  type RemoteSessions,
  type RemoteTransport,
} from "./remote.ts";
import type { AnnotationOperation, AnnotationResult, CaptureRef, WorkbenchEvent, WorkbenchSnapshot } from "./workbench";

export type RemoteEvent =
  | { kind: "workbench_event"; event: WorkbenchEvent }
  | { kind: "capture_progress"; session_id: string; progress: CaptureProgress; usage?: CaptureMemoryUsage }
  | { kind: "capture_updated"; update: { session_id: string; summary: CaptureSummary } }
  | { kind: "capture_triggered"; session_id: string; trigger: CaptureTriggerMetadata }
  | { kind: "capture_started" | "capture_finished" | "capture_imported" | "capture_closed" | "capture_changed"; session_id: string }
  | {
      kind: "session_control_changed";
      session_id: string;
      controller: RemoteSessionController | null;
      pending_request: RemoteControlRequest | null;
    }
  | {
      kind: "control_requested";
      session_id: string;
      controller_id: string;
      requester: RemoteSessionController;
      requested_at_ms: number;
    }
  | {
      kind: "control_request_denied";
      session_id: string;
      requester_id: string;
      controller_name: string;
    }
  | { kind: "clients_changed" }
  | { kind: "resync_required" | "authorization_changed" };

interface PollResult {
  sequence: string;
  resync: boolean;
  events: RemoteEvent[];
}

interface RemoteCatalogEntry {
  backend: "saleae_native" | "sigrok_native" | "legacy_rust";
  native: SigrokDecoderCatalogItem | null;
}

export interface RemoteHostEndpoint {
  hostId: string;
  origin: string;
  hostLabel: string;
  transport: RemoteTransport;
  /** True in mixed desktop mode (local + remote tabs in one window). False in standalone browser / dedicated remote window. */
  namespaced?: boolean;
}

const REMOTE_SESSION_PREFIX = "rhost:";
const REMOTE_DEVICE_PREFIX = "rdev:";

export function remoteSessionKey(hostId: string, rawSessionId: string): string {
  return `${REMOTE_SESSION_PREFIX}${hostId}:${rawSessionId}`;
}

export function parseRemoteSessionKey(uiSessionId?: string | null): { hostId: string; sessionId: string } | null {
  if (!uiSessionId || !uiSessionId.startsWith(REMOTE_SESSION_PREFIX)) return null;
  const rest = uiSessionId.slice(REMOTE_SESSION_PREFIX.length);
  const sep = rest.indexOf(":");
  if (sep <= 0) return null;
  return { hostId: rest.slice(0, sep), sessionId: rest.slice(sep + 1) };
}

export function isRemoteSessionId(uiSessionId?: string | null): boolean {
  return parseRemoteSessionKey(uiSessionId) !== null;
}

export function remoteDeviceKey(hostId: string, rawDeviceId: string): string {
  return `${REMOTE_DEVICE_PREFIX}${hostId}:${rawDeviceId}`;
}

export function parseRemoteDeviceKey(uiDeviceId?: string | null): { hostId: string; deviceId: string } | null {
  if (!uiDeviceId || !uiDeviceId.startsWith(REMOTE_DEVICE_PREFIX)) return null;
  const rest = uiDeviceId.slice(REMOTE_DEVICE_PREFIX.length);
  const sep = rest.indexOf(":");
  if (sep <= 0) return null;
  return { hostId: rest.slice(0, sep), deviceId: rest.slice(sep + 1) };
}

export function isRemoteDeviceId(uiDeviceId?: string | null): boolean {
  return parseRemoteDeviceKey(uiDeviceId) !== null;
}

let active: RemoteRuntime | null = null;
const desktopHosts = new Map<string, RemoteRuntime>();
let activeDesktopRemote: RemoteRuntime | null = null;

/** Returns the standalone remote runtime (browser web.html or dedicated Plan A desktop remote window). Null in main mixed desktop window. */
export const currentRemoteRuntime = () => active;

/** Resolves the RemoteRuntime owning a given UI session ID (standalone runtime or mixed-mode desktop host). */
export function remoteRuntimeForSession(sessionId?: string | null): RemoteRuntime | null {
  if (active) return active;
  const parsed = parseRemoteSessionKey(sessionId);
  return parsed ? desktopHosts.get(parsed.hostId) ?? null : null;
}

/** Resolves the RemoteRuntime owning a given UI device ID (standalone runtime or mixed-mode desktop host). */
export function remoteRuntimeForDevice(deviceId?: string | null): RemoteRuntime | null {
  if (active) return active;
  const parsed = parseRemoteDeviceKey(deviceId);
  return parsed ? desktopHosts.get(parsed.hostId) ?? null : null;
}

/** Tracks which mixed-mode remote host corresponds to the currently focused tab (for session-less analyzer catalog / HLA queries). */
export function setActiveDesktopRemoteRuntime(runtime: RemoteRuntime | null) {
  activeDesktopRemote = runtime;
}

/** Returns the active remote runtime for session-less calls (standalone runtime, or active tab's remote host in mixed desktop mode). */
export function activeRemoteRuntime(): RemoteRuntime | null {
  return active ?? activeDesktopRemote;
}

export function listDesktopRemoteRuntimes(): RemoteRuntime[] {
  return Array.from(desktopHosts.values());
}

export const hasWorkbenchRuntime = () => active !== null || (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window);
export const workbenchRequestId = () => typeof crypto.randomUUID === "function" ? crypto.randomUUID() : remoteId();

function isNativeFilesystemPath(filename: string): boolean {
  return filename.startsWith("/") || /^[A-Za-z]:[\\/]/.test(filename) || filename.startsWith("\\\\");
}

function isTauriEnvironment(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function saveBrowserFile(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name.split(/[\\/]/).pop() || "capture";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function copyBrowserText(text: string, filename: string) {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return;
    }
  } catch {}
  saveBrowserFile(new Blob([text], { type: "text/plain;charset=utf-8" }), filename);
}

export function pickBrowserCapture(): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".sigcap,.sal,.sr,.vcd,.pxl,.pxcap";
    input.hidden = true;
    const finish = () => {
      input.remove();
      resolve(input.files?.[0] ?? null);
    };
    input.addEventListener("change", finish, { once: true });
    input.addEventListener("cancel", finish, { once: true });
    document.body.append(input);
    input.click();
  });
}

export class RemoteCaptureCancelled extends Error {}

export class RemoteRuntime {
  readonly connection: RemoteConnection;
  readonly hostId: string | null;
  readonly origin: string | null;
  readonly hostLabel: string | null;
  readonly namespaced: boolean;
  private readonly transport: RemoteTransport;
  private readonly controller = new AbortController();
  private readonly references = new Map<string, CaptureRef>();
  private readonly pendingReferences = new Map<string, Promise<CaptureRef>>();
  private readonly listeners = new Set<(event: RemoteEvent) => void>();
  private readonly owned = new Set<string>();
  private readonly remoteSessions = new Set<string>();
  private readonly controlled = new Set<string>();
  private readonly controllers = new Map<string, RemoteSessionController | null>();
  private readonly pendingRequests = new Map<string, RemoteControlRequest | null>();
  private clientsList: RemoteClient[] = [];
  private hardwareLocks: RemoteHardwareLock[] = [];
  private readonly importing = new Set<string>();
  private readonly jobs = new Map<string, string>();
  private catalogRequest: Promise<RemoteCatalogEntry[]> | null = null;

  constructor(connection: RemoteConnection, endpoint?: RemoteHostEndpoint) {
    this.connection = connection;
    this.hostId = endpoint?.hostId ?? null;
    this.origin = endpoint?.origin ?? null;
    this.hostLabel = endpoint?.hostLabel ?? null;
    this.namespaced = Boolean(endpoint?.namespaced && endpoint.hostId);
    this.transport = endpoint?.transport ?? browserRemoteTransport;
    this.clientsList = [connection.client];
    if (this.namespaced && this.hostId) {
      desktopHosts.set(this.hostId, this);
    } else {
      active = this;
    }
  }

  dispose() {
    this.controller.abort();
    this.listeners.clear();
    if (active === this) active = null;
    if (activeDesktopRemote === this) activeDesktopRemote = null;
    if (this.namespaced && this.hostId && desktopHosts.get(this.hostId) === this) {
      desktopHosts.delete(this.hostId);
    }
    if (this.hostId && isTauriEnvironment()) {
      void closeDesktopRemoteHost(this.hostId).catch(() => undefined);
    }
  }

  toUiSessionId(wireSessionId: string): string {
    if (!this.namespaced || !this.hostId) return wireSessionId;
    if (wireSessionId.startsWith(`${REMOTE_SESSION_PREFIX}${this.hostId}:`)) return wireSessionId;
    return remoteSessionKey(this.hostId, wireSessionId);
  }

  toWireSessionId(uiSessionId: string): string {
    if (!this.namespaced || !this.hostId) return uiSessionId;
    const parsed = parseRemoteSessionKey(uiSessionId);
    if (parsed && parsed.hostId === this.hostId) return parsed.sessionId;
    return uiSessionId;
  }

  toUiDeviceId(wireDeviceId: string): string {
    if (!this.namespaced || !this.hostId) return wireDeviceId;
    if (wireDeviceId.startsWith(`${REMOTE_DEVICE_PREFIX}${this.hostId}:`)) return wireDeviceId;
    return remoteDeviceKey(this.hostId, wireDeviceId);
  }

  toWireDeviceId(uiDeviceId: string): string {
    if (!this.namespaced || !this.hostId) return uiDeviceId;
    const parsed = parseRemoteDeviceKey(uiDeviceId);
    if (parsed && parsed.hostId === this.hostId) return parsed.deviceId;
    return uiDeviceId;
  }

  private wireSessionPath(uiSessionId: string, suffix: string): string {
    return sessionPath(this.toWireSessionId(uiSessionId), suffix);
  }

  private rewriteCaptureRefToUi(ref: CaptureRef): CaptureRef {
    if (!this.namespaced) return ref;
    return { ...ref, session_id: this.toUiSessionId(ref.session_id) };
  }

  private rewriteMetadataToUi(metadata: CaptureMetadata): CaptureMetadata {
    if (!this.namespaced || !metadata?.source_device) return metadata;
    return { ...metadata, source_device: this.toUiDeviceId(metadata.source_device) };
  }

  private rewriteSummaryToUi(summary: CaptureSummary): CaptureSummary {
    if (!this.namespaced || !summary?.metadata) return summary;
    return { ...summary, metadata: this.rewriteMetadataToUi(summary.metadata) };
  }

  private rewriteWorkbenchEvent(event: WorkbenchEvent): WorkbenchEvent {
    if (!this.namespaced) return event;
    switch (event.kind) {
      case "session_released":
        return { ...event, session_id: this.toUiSessionId(event.session_id) };
      case "annotations_changed":
        return {
          ...event,
          result: {
            ...event.result,
            capture: this.rewriteCaptureRefToUi(event.result.capture),
          },
        };
      default:
        return { ...event, capture: this.rewriteCaptureRefToUi(event.capture) };
    }
  }

  private rewriteEvent(event: RemoteEvent): RemoteEvent {
    if (!this.namespaced) return event;
    switch (event.kind) {
      case "workbench_event":
        return { kind: "workbench_event", event: this.rewriteWorkbenchEvent(event.event) };
      case "capture_updated":
        return {
          kind: "capture_updated",
          update: {
            ...event.update,
            session_id: this.toUiSessionId(event.update.session_id),
            summary: this.rewriteSummaryToUi(event.update.summary),
          },
        };
      case "capture_progress":
      case "capture_triggered":
      case "capture_started":
      case "capture_finished":
      case "capture_imported":
      case "capture_closed":
      case "capture_changed":
      case "session_control_changed":
      case "control_requested":
      case "control_request_denied":
        return { ...event, session_id: this.toUiSessionId(event.session_id) };
      default:
        return event;
    }
  }

  subscribe(listener: (event: RemoteEvent) => void) {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  }

  private applyControlUpdate(
    sessionId: string,
    controller: RemoteSessionController | null,
    pendingRequest: RemoteControlRequest | null,
  ) {
    this.controllers.set(sessionId, controller);
    this.pendingRequests.set(sessionId, pendingRequest);
    const isMine = controller?.id === this.connection.client.id;
    if (isMine) this.controlled.add(sessionId);
    else this.controlled.delete(sessionId);
    if (this.remoteSessions.has(sessionId)) {
      if (isMine) this.owned.add(sessionId);
      else this.owned.delete(sessionId);
    }
  }

  async poll(onOnline: (online: boolean) => void, onRevoked: () => void) {
    const signal = this.controller.signal;
    let sequence = "0";
    while (!signal.aborted) {
      try {
        const next = await this.request<PollResult>("/events", { after: sequence });
        if (signal.aborted) return;
        sequence = next.sequence;
        onOnline(true);
        if (next.resync || next.events.length === 0) {
          for (const listener of this.listeners) listener({ kind: "resync_required" });
        }
        for (const rawEvent of next.events) {
          const event = this.rewriteEvent(rawEvent);
          if (event.kind === "session_control_changed") {
            this.applyControlUpdate(event.session_id, event.controller, event.pending_request);
          }
          for (const listener of this.listeners) listener(event);
        }
      } catch (error) {
        if (signal.aborted) return;
        if (error instanceof RemoteError && error.status === 401) {
          onRevoked();
          return;
        }
        onOnline(false);
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }
    }
  }

  rawRequest(path: string, body?: unknown, raw = false): Promise<Response> {
    return this.transport.request(path, body, this.controller.signal, raw);
  }

  async request<T>(path: string, body?: unknown): Promise<T> {
    return (await this.rawRequest(path, body)).json();
  }

  async devices(): Promise<DeviceInfo[]> {
    const list = await this.request<DeviceInfo[]>("/devices");
    if (!this.namespaced) return list;
    return list.map((device) => ({
      ...device,
      id: this.toUiDeviceId(device.id),
    }));
  }

  async capabilities(deviceId: string): Promise<HardwareCaptureCapabilities> {
    const caps = await this.request<HardwareCaptureCapabilities>(
      `/devices/${encodeURIComponent(this.toWireDeviceId(deviceId))}/capabilities`,
    );
    if (!this.namespaced || !caps.device_id) return caps;
    return { ...caps, device_id: this.toUiDeviceId(caps.device_id) };
  }

  prepareDevice(deviceId: string): Promise<void> {
    return this.request<void>(
      `/devices/${encodeURIComponent(this.toWireDeviceId(deviceId))}/configure`,
      { kind: "prepare" },
    );
  }

  configurePwm(deviceId: string, settings: PwmSettings): Promise<PwmConfiguration> {
    return this.request<PwmConfiguration>(
      `/devices/${encodeURIComponent(this.toWireDeviceId(deviceId))}/configure`,
      { kind: "pwm", settings },
    );
  }

  async list(): Promise<RemoteSessions> {
    const rawListing = await this.request<RemoteSessions>("/sessions");
    const listing: RemoteSessions = !this.namespaced
      ? rawListing
      : {
          ...rawListing,
          sessions: rawListing.sessions.map((session) => ({
            ...session,
            id: this.toUiSessionId(session.id),
            capture: this.rewriteCaptureRefToUi(session.capture),
            metadata: this.rewriteMetadataToUi(session.metadata),
          })),
          captures: rawListing.captures.map((job) => ({
            ...job,
            session_id: this.toUiSessionId(job.session_id),
            settings: job.settings
              ? { ...job.settings, device_id: this.toUiDeviceId(job.settings.device_id) }
              : undefined,
            summary: job.summary ? this.rewriteSummaryToUi(job.summary) : null,
          })),
          hardware_busy: rawListing.hardware_busy?.map((lock) => ({
            ...lock,
            session_id: this.toUiSessionId(lock.session_id),
            device_id: lock.device_id ? this.toUiDeviceId(lock.device_id) : lock.device_id,
          })),
        };

    const activeIds = new Set<string>();
    for (const session of listing.sessions) {
      activeIds.add(session.id);
      this.references.set(session.id, session.capture);
      if (session.remote_session ?? session.owned) this.remoteSessions.add(session.id);
      else this.remoteSessions.delete(session.id);
      if (session.owned) this.owned.add(session.id);
      else this.owned.delete(session.id);
      const controlledByMe = session.controlled_by_me ?? (this.connection.can_edit || this.connection.can_capture);
      if (controlledByMe) this.controlled.add(session.id);
      else this.controlled.delete(session.id);
      this.controllers.set(
        session.id,
        session.controller !== undefined
          ? session.controller
          : controlledByMe
            ? { id: this.connection.client.id, name: this.connection.client.name }
            : null,
      );
      this.pendingRequests.set(session.id, session.pending_control_request ?? null);
    }
    for (const knownId of Array.from(this.controllers.keys())) {
      if (!activeIds.has(knownId)) {
        this.controllers.delete(knownId);
        this.pendingRequests.delete(knownId);
        this.controlled.delete(knownId);
        this.remoteSessions.delete(knownId);
      }
    }
    if (listing.clients) this.clientsList = listing.clients;
    if (listing.hardware_busy) this.hardwareLocks = listing.hardware_busy;
    for (const job of listing.captures) {
      if (!job.owned) continue;
      if (job.state === "running") this.jobs.set(job.session_id, job.id);
      else {
        if (this.jobs.get(job.session_id) === job.id) this.jobs.delete(job.session_id);
        if (!job.summary && !listing.sessions.some((session) => session.id === job.session_id)) {
          this.owned.delete(job.session_id);
          this.forgetReference(job.session_id);
        }
      }
    }
    return listing;
  }

  owns(id: string) { return this.owned.has(id); }
  controls(id: string) {
    if (this.controlled.has(id)) return true;
    if (this.controllers.has(id)) return false;
    return this.connection.can_edit || this.connection.can_capture;
  }
  controllerOf(id: string): RemoteSessionController | null { return this.controllers.get(id) ?? null; }
  pendingRequestOf(id: string): RemoteControlRequest | null { return this.pendingRequests.get(id) ?? null; }
  clients(): RemoteClient[] { return this.clientsList; }
  hardwareBusy(): RemoteHardwareLock[] { return this.hardwareLocks; }
  deviceBusyByOther(deviceId: string): RemoteHardwareLock | null {
    return (
      this.hardwareLocks.find(
        (lock) =>
          lock.client_id !== this.connection.client.id &&
          (lock.device_id === deviceId || !lock.device_id || !deviceId),
      ) ?? null
    );
  }
  hasImportInFlight() { return this.importing.size > 0; }

  async renameClient(name: string): Promise<RemoteClient> {
    const result = await this.request<{ client: RemoteClient }>("/client/name", { name: name.trim() });
    this.connection.client.name = result.client.name;
    saveRemoteDisplayName(result.client.name);
    this.clientsList = this.clientsList.map((c) => (c.id === result.client.id ? { ...c, name: result.client.name } : c));
    return result.client;
  }

  async claimControl(id: string) {
    const result = await this.request<{ ok: boolean; control: { controller_id: string | null; controller_name: string | null; pending_request: RemoteControlRequest | null } }>(
      this.wireSessionPath(id, "control/claim"),
      {},
    );
    this.applyControlUpdate(
      id,
      result.control.controller_id ? { id: result.control.controller_id, name: result.control.controller_name ?? "Browser" } : null,
      result.control.pending_request,
    );
    return result;
  }

  async requestControl(id: string) {
    const result = await this.request<{ ok: boolean; granted: boolean; control: { controller_id: string | null; controller_name: string | null; pending_request: RemoteControlRequest | null } }>(
      this.wireSessionPath(id, "control/request"),
      {},
    );
    this.applyControlUpdate(
      id,
      result.control.controller_id ? { id: result.control.controller_id, name: result.control.controller_name ?? "Browser" } : null,
      result.control.pending_request,
    );
    return result;
  }

  async respondControlRequest(id: string, approve: boolean, requesterId?: string) {
    const result = await this.request<{ ok: boolean; approved: boolean; control: { controller_id: string | null; controller_name: string | null; pending_request: RemoteControlRequest | null } }>(
      this.wireSessionPath(id, "control/respond"),
      requesterId ? { approve, requester_id: requesterId } : { approve },
    );
    this.applyControlUpdate(
      id,
      result.control.controller_id ? { id: result.control.controller_id, name: result.control.controller_name ?? "Browser" } : null,
      result.control.pending_request,
    );
    return result;
  }

  async transferControl(id: string, targetClientId: string) {
    const result = await this.request<{ ok: boolean; control: { controller_id: string | null; controller_name: string | null; pending_request: RemoteControlRequest | null } }>(
      this.wireSessionPath(id, "control/transfer"),
      { target_client_id: targetClientId },
    );
    this.applyControlUpdate(
      id,
      result.control.controller_id ? { id: result.control.controller_id, name: result.control.controller_name ?? "Browser" } : null,
      result.control.pending_request,
    );
    return result;
  }

  async releaseControl(id: string) {
    const result = await this.request<{ ok: boolean; control: { controller_id: string | null; controller_name: string | null; pending_request: RemoteControlRequest | null } }>(
      this.wireSessionPath(id, "control/release"),
      {},
    );
    this.applyControlUpdate(id, null, null);
    return result;
  }

  async snapshot(id: string): Promise<WorkbenchSnapshot> {
    const raw = await this.request<WorkbenchSnapshot>(this.wireSessionPath(id, "snapshot"));
    const value: WorkbenchSnapshot = !this.namespaced
      ? raw
      : {
          ...raw,
          context: { ...raw.context, session_id: this.toUiSessionId(raw.context.session_id) },
        };
    this.references.set(id, value.context);
    return value;
  }

  async replaceAnalyzers(snapshot: WorkbenchSnapshot, analyzers: SaleaeAnalyzerMetadata[]): Promise<{ capture: CaptureRef; config_revision: string }> {
    const { session_id } = snapshot.context;
    const request = {
      capture: this.captureRef(snapshot.context),
      expected_config_revision: snapshot.context.config_revision,
      request_id: workbenchRequestId(),
      analyzers,
    };
    const result = await this.request<{ capture: CaptureRef; config_revision: string }>(
      this.wireSessionPath(session_id, "analysis/configuration"),
      request,
    );
    return { ...result, capture: this.rewriteCaptureRefToUi(result.capture) };
  }

  async applyAnnotations(snapshot: WorkbenchSnapshot, operations: AnnotationOperation[]): Promise<AnnotationResult> {
    const { session_id } = snapshot.context;
    const request = {
      capture: this.captureRef(snapshot.context),
      expected_annotation_revision: snapshot.context.annotation_revision,
      request_id: workbenchRequestId(),
      preview: false,
      operations,
    };
    const result = await this.request<AnnotationResult>(
      this.wireSessionPath(session_id, "annotations"),
      request,
    );
    return { ...result, capture: this.rewriteCaptureRefToUi(result.capture) };
  }

  async undoAnnotations(snapshot: WorkbenchSnapshot): Promise<AnnotationResult> {
    const { session_id } = snapshot.context;
    const request = {
      capture: this.captureRef(snapshot.context),
      expected_annotation_revision: snapshot.context.annotation_revision,
      batch_id: snapshot.undo_batch_id,
      request_id: workbenchRequestId(),
      preview: false,
    };
    const result = await this.request<AnnotationResult>(
      this.wireSessionPath(session_id, "undo"),
      request,
    );
    return { ...result, capture: this.rewriteCaptureRefToUi(result.capture) };
  }

  async writePresentation(snapshot: WorkbenchSnapshot, value: CapturePresentation): Promise<PresentationStatus> {
    const { session_id } = snapshot.context;
    const request = {
      capture: this.captureRef(snapshot.context),
      expected_revision: snapshot.presentation?.revision ?? "0",
      value,
    };
    return this.request<PresentationStatus>(
      this.wireSessionPath(session_id, "presentation"),
      request,
    );
  }

  private forgetReference(id: string) {
    this.references.delete(id);
    this.pendingReferences.delete(id);
  }

  async reference(id: string): Promise<CaptureRef> {
    const stored = this.references.get(id);
    if (stored) return stored;
    const pending = this.pendingReferences.get(id);
    if (pending) return pending;
    const request: Promise<CaptureRef> = this.request<CaptureRef>(this.wireSessionPath(id, "context"))
      .then((raw) => {
        const reference = this.rewriteCaptureRefToUi(raw);
        if (this.pendingReferences.get(id) === request && !this.references.has(id)) this.references.set(id, reference);
        return reference;
      })
      .finally(() => {
        if (this.pendingReferences.get(id) === request) this.pendingReferences.delete(id);
      });
    this.pendingReferences.set(id, request);
    return request;
  }

  async captureRequest<T>(id: string, endpoint: string, fields: object): Promise<T> {
    const capture = await this.reference(id);
    return this.request<T>(this.wireSessionPath(id, endpoint), { ...fields, capture: this.captureRef(capture) });
  }

  private captureRef({ session_id, capture_id, data_revision }: CaptureRef) {
    return { session_id: this.toWireSessionId(session_id), capture_id, data_revision };
  }

  private async viewportRequest<T>(id: string, retryable: boolean, send: (capture: CaptureRef) => Promise<T>): Promise<T> {
    const reference = await this.reference(id);
    try {
      return await send(this.captureRef(reference));
    } catch (error) {
      if (!(error instanceof RemoteError) || error.status !== 409 || this.controller.signal.aborted) throw error;
      if (this.references.get(id) === reference) this.forgetReference(id);
      if (!retryable) throw error;
      const current = await this.reference(id);
      if (current.capture_id !== reference.capture_id || current.data_revision === reference.data_revision) throw error;
      return send(this.captureRef(current));
    }
  }

  frame(id: string, request: GraphFrameRequest) {
    return this.viewportRequest(id, !request.view || request.view.kind === "keep_current", async (capture) =>
      (await this.rawRequest(this.wireSessionPath(id, "frame"), { capture, request })).arrayBuffer());
  }

  view(id: string, action: { kind: "gesture"; intent: ViewIntent } | { kind: "limits"; limits: ViewLimits }) {
    return this.viewportRequest(id, action.kind === "limits", (capture) =>
      this.request<SessionView>(this.wireSessionPath(id, "view"), { capture, action }));
  }

  private async readAnalysis<T>(path: string, body?: object): Promise<T> {
    for (const delay of [120, 240, 480]) {
      try {
        return await this.request<T>(path, body);
      } catch (error) {
        if (!(error instanceof RemoteError) || error.status !== 429 || this.controller.signal.aborted) throw error;
        await new Promise((resolve) => setTimeout(resolve, delay));
      }
    }
    return this.request<T>(path, body);
  }

  private async queryAnalysis<T>(id: string, query: object): Promise<T> {
    const capture = this.captureRef(await this.reference(id));
    return this.readAnalysis<T>(this.wireSessionPath(id, "analysis/query"), { capture, query });
  }

  async catalog(backend: RemoteCatalogEntry["backend"]): Promise<SigrokDecoderCatalog> {
    this.catalogRequest ??= this.readAnalysis<RemoteCatalogEntry[]>("/analyzers/catalog").catch((error) => {
      this.catalogRequest = null;
      throw error;
    });
    const decoders = (await this.catalogRequest).flatMap((entry) => entry.backend === backend && entry.native ? [entry.native] : []);
    const python_decoder_count = decoders.filter((item) => item.kind === "python").length;
    return { decoders, c_decoder_count: decoders.length - python_decoder_count, python_decoder_count };
  }

  hlaExtensions(): Promise<UiExtensionPackage[]> {
    return this.readAnalysis<UiExtensionPackage[]>("/analyzers/hla");
  }

  inspectHla(manifestPath: string, entryPoint: string): Promise<HlaExtensionMetadata> {
    return this.readAnalysis<HlaExtensionMetadata>("/analyzers/hla/inspect", {
      manifest_path: manifestPath,
      entry_point: entryPoint,
    });
  }

  cancelHla(): Promise<void> {
    return this.request<void>("/analyzers/hla/cancel", {});
  }

  slice(id: string, { start, end, ...request }: AnalyzerDecodeFrameSliceRequest, analyzerId = "remote-analyzer") {
    return this.queryAnalysis<AnalyzerDecodeFrameSliceResult>(id, {
      kind: "slice", request: { ...request, analyzer_id: analyzerId }, start, end,
    });
  }

  async decodedBatch(id: string, requests: AnalyzerDecodeBatchRequest[]) {
    const results = [];
    for (const request of requests) {
      const frames = [];
      let count = 1;
      for (let start = 0; start < count; start += 512) {
        const page = await this.slice(id, { ...request, start, end: start + 512 }, request.analyzer_id);
        count = page.frame_count;
        if (count > 100_000) throw new Error("Too many frames for an eager decode; use the paged analysis table");
        frames.push(...page.frames);
      }
      results.push({ analyzer_id: request.analyzer_id, frames });
    }
    return results;
  }

  async decodeSummary(id: string, requests: AnalyzerDecodeBatchRequest[]) {
    const results = [];
    for (const request of requests) {
      const result = await this.slice(id, { ...request, start: 0, end: 0 }, request.analyzer_id);
      results.push({ analyzer_id: request.analyzer_id, frame_count: result.frame_count });
    }
    return results;
  }

  table(id: string, requests: AnalyzerFrameTableRequest[], query: string, start: number, end: number) {
    return this.queryAnalysis<AnalyzerFrameTableWindow>(id, { kind: "table", requests, query, start, end });
  }

  async start(id: string, settings: CaptureSettings, callbacks: CaptureCallbacks, analyzers: DemoAnalyzerSettings[], protocolTrigger?: ProtocolTriggerConfig) {
    const replace = this.owned.has(id) ? this.captureRef(await this.reference(id)) : undefined;
    const stop = this.subscribe((event) => {
      if (event.kind === "capture_updated" && event.update.session_id === id) callbacks.onSummary?.(event.update.summary);
      if (event.kind === "capture_triggered" && event.session_id === id) callbacks.onTrigger?.(event.trigger);
      if (event.kind === "capture_progress" && event.session_id === id) callbacks.onProgress?.(event.progress);
    });
    const wireSettings: CaptureSettings = this.namespaced
      ? { ...settings, device_id: this.toWireDeviceId(settings.device_id) }
      : settings;
    try {
      let job = await this.request<RemoteJob>("/captures", {
        session_id: this.toWireSessionId(id),
        replace,
        settings: wireSettings,
        protocol_trigger: protocolTrigger,
        analyzers: analyzers.flatMap(({ settings }) => settings.protocol === "Native" || settings.protocol === "Hla" ? [] : [settings]),
      });
      this.forgetReference(id);
      this.jobs.set(id, job.id);
      while (job.state === "running" && !this.controller.signal.aborted) {
        await new Promise((resolve) => setTimeout(resolve, 250));
        try { job = await this.request(`/captures/${job.id}`); }
        catch (error) {
          if (error instanceof RemoteError && error.status < 500) throw error;
          if (this.controller.signal.aborted) throw error;
        }
      }
      this.forgetReference(id);
      if (!job.summary) {
        await this.list().catch(() => undefined);
        if (job.state === "cancelled") throw new RemoteCaptureCancelled(job.error ?? "Capture cancelled");
        throw new Error(job.error ?? "Capture stopped before producing data");
      }
      this.owned.add(id);
      this.remoteSessions.add(id);
      this.applyControlUpdate(id, { id: this.connection.client.id, name: this.connection.client.name }, null);
      return this.rewriteSummaryToUi(job.summary);
    } finally {
      stop();
      this.jobs.delete(id);
    }
  }

  async cancel(id: string) {
    let job = this.jobs.get(id);
    if (!job) {
      await this.list();
      job = this.jobs.get(id);
    }
    if (!job) throw new Error("Only the browser that started this capture can stop it");
    await this.request(`/captures/${job}/cancel`, {});
  }

  async release(id: string) {
    if (this.owns(id)) await this.captureRequest(id, "release", {});
    this.forgetReference(id);
    this.owned.delete(id);
    this.remoteSessions.delete(id);
    this.controlled.delete(id);
    this.controllers.delete(id);
    this.pendingRequests.delete(id);
  }

  async trim(id: string, request: TrimCaptureRequest) {
    const summary = await this.captureRequest<CaptureSummary>(id, "trim", request);
    this.forgetReference(id);
    return this.rewriteSummaryToUi(summary);
  }

  async import(file: File): Promise<OpenCaptureResult & { session_id: string }> {
    const format = file.name.split(".").pop()?.toLowerCase();
    if (
      format !== "sigcap" &&
      format !== "sal" &&
      format !== "sr" &&
      format !== "vcd" &&
      format !== "pxl" &&
      format !== "pxcap"
    ) {
      throw new Error("Select a SIGCAP, SAL, SR, VCD, PXL, or PXCAP capture");
    }
    if (file.size > 32 * 1024 * 1024) throw new Error("Capture upload exceeds 32 MiB");
    const id = remoteId();
    this.importing.add(id);
    try {
      const response = await this.rawRequest(`/sessions/import/${format}`, file, true);
      const raw = await response.json() as OpenCaptureResult & { session_id: string };
      const uiSessionId = this.toUiSessionId(raw.session_id);
      const opened = { ...raw, session_id: uiSessionId };
      this.owned.add(uiSessionId);
      this.remoteSessions.add(uiSessionId);
      this.applyControlUpdate(uiSessionId, { id: this.connection.client.id, name: this.connection.client.name }, null);
      return opened;
    } finally {
      this.importing.delete(id);
    }
  }

  async save(id: string, filename: string, format: string, session?: SaleaeSessionMetadata) {
    const capture = this.captureRef(await this.reference(id));
    const response = await this.rawRequest(this.wireSessionPath(id, `export/${format}`), {
      capture, name: session?.name ?? filename, notes: session?.notes ?? "",
    });
    if (isTauriEnvironment() && isNativeFilesystemPath(filename)) {
      await writeDesktopBinaryFile(filename, new Uint8Array(await response.arrayBuffer()));
      return;
    }
    saveBrowserFile(await response.blob(), filename);
  }
}
