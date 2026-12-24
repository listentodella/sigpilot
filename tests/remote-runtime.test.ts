import assert from "node:assert/strict";
import test, { type TestContext } from "node:test";
import {
  activeRemoteRuntime,
  currentRemoteRuntime,
  remoteDeviceKey,
  RemoteRuntime,
  remoteRuntimeForDevice,
  remoteRuntimeForSession,
  remoteSessionKey,
  setActiveDesktopRemoteRuntime,
} from "../src/lib/remoteRuntime.ts";

function viewportFixture(context: TestContext, nextCapture = "usb-1") {
  const runtime = new RemoteRuntime({
    client: { id: "owner", name: "Browser" }, share_mode: "protected", can_capture: true, can_edit: false,
  });
  context.after(() => runtime.dispose());
  const requests: string[] = [];
  let revision = 0;
  context.mock.method(globalThis, "fetch", async (url: string, options: RequestInit) => {
    if (url.endsWith("/context")) {
      revision++;
      return Response.json({ session_id: "session", capture_id: revision === 1 ? "usb-1" : nextCapture, data_revision: String(revision) });
    }
    const { capture } = JSON.parse(String(options.body));
    requests.push(`${capture.capture_id}/${capture.data_revision}`);
    if (requests.length === 1) return Response.json({ error: "Capture changed" }, { status: 409 });
    return new Response("PXGF1");
  });
  return { runtime, requests };
}

const frame = { frame_id: 1, waveform: { start_sample: 0, sample_count: 1000, pixels: 100, channels: [0] }, analyzers: [] };

test("a live frame refreshes its revision once after the device finishes capturing", async (context) => {
  const { runtime, requests } = viewportFixture(context);
  const bytes = await runtime.frame("session", frame);
  assert.equal(new TextDecoder().decode(bytes), "PXGF1");
  assert.deepEqual(requests, ["usb-1/1", "usb-1/2"]);
});

test("a stale frame never replays against a replacement capture", async (context) => {
  const { runtime, requests } = viewportFixture(context, "usb-2");
  await assert.rejects(runtime.frame("session", frame), /Capture changed/);
  assert.deepEqual(requests, ["usb-1/1"]);
  assert.equal((await runtime.reference("session")).capture_id, "usb-2");
});

test("a viewport conflict clears the cache without applying a relative pan twice", async (context) => {
  const { runtime, requests } = viewportFixture(context);
  const intent = { kind: "pan_samples" as const, delta_samples: 10 };
  await assert.rejects(runtime.view("session", { kind: "gesture", intent }), /Capture changed/);
  assert.deepEqual(requests, ["usb-1/1"]);
  assert.equal((await runtime.reference("session")).data_revision, "2");
});

test("stopping before the first USB block releases the tab for a fresh capture", async (context) => {
  const runtime = new RemoteRuntime({
    client: { id: "owner", name: "Browser" }, share_mode: "protected", can_capture: true, can_edit: false,
  });
  context.after(() => runtime.dispose());
  const job = { id: "job", session_id: "session", owned: true, summary: null };
  const capture = { session_id: "session", capture_id: "usb-1", data_revision: "1" };
  let running = true;
  context.mock.method(globalThis, "fetch", async (url: string) => {
    if (url.endsWith("/context")) return Response.json({ ...capture, capture_id: "usb-2" });
    assert.equal(url, "/api/v1/sessions");
    return Response.json({
      sessions: running ? [{ id: "session", capture, owned: true }] : [],
      captures: [{ ...job, state: running ? "running" : "cancelled" }],
    });
  });
  await runtime.list();
  assert.equal(runtime.owns("session"), true);
  assert.equal((await runtime.reference("session")).capture_id, "usb-1");
  running = false;
  await runtime.list();
  assert.equal(runtime.owns("session"), false);
  assert.equal((await runtime.reference("session")).capture_id, "usb-2");
});

test("multi-browser session control, hardware locks, and client rename stay synchronized", async (context) => {
  const runtime = new RemoteRuntime({
    client: { id: "bob", name: "Browser #2", online: true },
    share_mode: "public_view",
    can_capture: true,
    can_edit: true,
  });
  context.after(() => runtime.dispose());
  const capture = { session_id: "demo", capture_id: "cap-1", data_revision: "1" };
  context.mock.method(globalThis, "fetch", async (url: string, options?: RequestInit) => {
    if (url === "/api/v1/sessions") {
      return Response.json({
        sessions: [
          {
            id: "demo",
            capture,
            owned: false,
            remote_session: false,
            controlled_by_me: false,
            controller: { id: "alice", name: "Alice" },
            pending_control_request: null,
          },
        ],
        captures: [],
        clients: [
          { id: "alice", name: "Alice", online: true },
          { id: "bob", name: "Browser #2", online: true },
        ],
        hardware_busy: [
          { device_id: "saleae-1", job_id: "job-1", session_id: "remote-a", client_id: "alice", client_name: "Alice" },
        ],
      });
    }
    if (url === "/api/v1/sessions/demo/control/request") {
      return Response.json({
        ok: true,
        granted: false,
        control: {
          controller_id: "alice",
          controller_name: "Alice",
          pending_request: { requester_id: "bob", requester_name: "Browser #2", requested_at_ms: 1000 },
        },
      });
    }
    if (url === "/api/v1/sessions/demo/control/claim") {
      return Response.json({
        ok: true,
        control: { controller_id: "bob", controller_name: "Bob-Lab", pending_request: null },
      });
    }
    if (url === "/api/v1/client/name") {
      const body = JSON.parse(String(options?.body));
      return Response.json({ client: { id: "bob", name: body.name, online: true } });
    }
    throw new Error(`Unexpected fetch: ${url}`);
  });

  await runtime.list();
  assert.equal(runtime.controls("demo"), false);
  assert.equal(runtime.controllerOf("demo")?.name, "Alice");
  assert.equal(runtime.clients().length, 2);
  assert.equal(runtime.deviceBusyByOther("saleae-1")?.client_name, "Alice");
  assert.equal(runtime.deviceBusyByOther("demo"), null);

  const req = await runtime.requestControl("demo");
  assert.equal(req.granted, false);
  assert.equal(runtime.pendingRequestOf("demo")?.requester_id, "bob");

  const renamed = await runtime.renameClient("Bob-Lab");
  assert.equal(renamed.name, "Bob-Lab");
  assert.equal(runtime.connection.client.name, "Bob-Lab");

  await runtime.claimControl("demo");
  assert.equal(runtime.controls("demo"), true);
  assert.equal(runtime.controllerOf("demo")?.id, "bob");
});

test("mixed desktop mode namespaces multiple remote hosts without colliding with local sessions", async (context) => {
  const hostCalls: { host: string; path: string; body?: unknown }[] = [];
  const makeTransport = (host: string) => ({
    async request(path: string, body?: unknown) {
      hostCalls.push({ host, path, body });
      if (path === "/sessions") {
        return Response.json({
          sessions: [
            {
              id: "demo",
              capture: { session_id: "demo", capture_id: `cap-${host}`, data_revision: "1" },
              owned: false,
              controlled_by_me: true,
              controller: { id: "c1", name: "Desktop" },
            },
          ],
          captures: [],
          clients: [{ id: "c1", name: "Desktop", online: true }],
          hardware_busy: [
            { device_id: "saleae-0", job_id: "j1", session_id: "demo", client_id: "other", client_name: "Lab" },
          ],
        });
      }
      if (path === "/devices") {
        return Response.json([{ id: "saleae-0", label: `Saleae (${host})`, ready: true }]);
      }
      if (path === "/sessions/demo/snapshot") {
        return Response.json({
          context: { session_id: "demo", capture_id: `cap-${host}`, data_revision: "1", annotation_revision: "0", annotation_count: "0" },
          annotations: [],
        });
      }
      if (path === "/sessions/demo/presentation") {
        return Response.json({ revision: "1", value: (body as { value: unknown }).value });
      }
      throw new Error(`Unexpected ${host} request: ${path}`);
    },
  });

  const hostA = new RemoteRuntime(
    { client: { id: "c1", name: "Desktop" }, share_mode: "public_view", can_capture: true, can_edit: true },
    { hostId: "rh-a", origin: "http://192.168.1.10:10532", hostLabel: "192.168.1.10:10532", transport: makeTransport("A"), namespaced: true },
  );
  const hostB = new RemoteRuntime(
    { client: { id: "c1", name: "Desktop" }, share_mode: "public_view", can_capture: true, can_edit: true },
    { hostId: "rh-b", origin: "http://192.168.1.20:10532", hostLabel: "192.168.1.20:10532", transport: makeTransport("B"), namespaced: true },
  );
  context.after(() => {
    hostA.dispose();
    hostB.dispose();
  });

  // Mixed-mode desktop hosts never overwrite standalone currentRemoteRuntime()
  assert.equal(currentRemoteRuntime(), null);
  assert.equal(remoteRuntimeForSession("demo"), null);
  assert.equal(remoteRuntimeForDevice("saleae-0"), null);

  const listA = await hostA.list();
  const listB = await hostB.list();
  const uiSessionA = remoteSessionKey("rh-a", "demo");
  const uiSessionB = remoteSessionKey("rh-b", "demo");
  assert.equal(listA.sessions[0].id, uiSessionA);
  assert.equal(listB.sessions[0].id, uiSessionB);
  assert.equal(remoteRuntimeForSession(uiSessionA), hostA);
  assert.equal(remoteRuntimeForSession(uiSessionB), hostB);

  const devsA = await hostA.devices();
  const uiDevA = remoteDeviceKey("rh-a", "saleae-0");
  assert.equal(devsA[0].id, uiDevA);
  assert.equal(remoteRuntimeForDevice(uiDevA), hostA);
  assert.equal(hostA.deviceBusyByOther(uiDevA)?.client_name, "Lab");

  // Snapshot returns UI-namespaced session_id; outgoing presentation strips prefix back to wire "demo"
  const snapA = await hostA.snapshot(uiSessionA);
  assert.equal(snapA.context.session_id, uiSessionA);
  await hostA.writePresentation(snapA, { name: "Renamed", notes: "", layout: { labels: [], order: [], heights: [], hidden: [], manual: false, analog_channels: [], analog_sample_rate_hz: 0 } });
  const presCall = hostCalls.find((c) => c.host === "A" && c.path === "/sessions/demo/presentation");
  assert.ok(presCall);
  assert.equal((presCall.body as { capture: { session_id: string } }).capture.session_id, "demo");

  // Active remote tracking for session-less catalog/HLA queries
  setActiveDesktopRemoteRuntime(hostB);
  assert.equal(activeRemoteRuntime(), hostB);
  setActiveDesktopRemoteRuntime(null);
  assert.equal(activeRemoteRuntime(), null);
});

test("mixed desktop mode preserves namespaced source_device and supports re-capture in the same remote tab", async (context) => {
  let captureSeq = 0;
  const captureRequests: Array<{ session_id: string; replace?: { session_id: string; capture_id: string; data_revision: string }; settings: { device_id: string } }> = [];
  const wireSession = "remote-0123456789abcdef0123456789abcdef";
  const wireDevice = "usb:16c0:05dc:1:60";

  const transport: RemoteTransport = {
    async request(path, body) {
      if (path === `/devices/${encodeURIComponent(wireDevice)}/capabilities`) {
        return Response.json({ device_id: wireDevice, max_channels: 16 });
      }
      if (path === "/captures") {
        captureSeq += 1;
        captureRequests.push(body as (typeof captureRequests)[number]);
        return Response.json({
          id: `job-${captureSeq}`,
          session_id: wireSession,
          state: "completed",
          error: null,
          owned: true,
          summary: {
            bytes: 1024,
            metadata: {
              sample_count: 1024,
              sample_rate_hz: 25_000_000,
              channel_count: 8,
              unitsize: 1,
              source_device: wireDevice,
              captured_at: `2026-12-24T00:00:0${captureSeq}Z`,
              labels: [],
            },
          },
        });
      }
      if (path === `/sessions/${wireSession}/context`) {
        return Response.json({
          session_id: wireSession,
          capture_id: `cap-${captureSeq}`,
          data_revision: String(captureSeq),
        });
      }
      if (path === "/sessions") {
        return Response.json({
          sessions: [
            {
              id: wireSession,
              metadata: { sample_count: 1024, sample_rate_hz: 25_000_000, channel_count: 8, unitsize: 1, source_device: wireDevice, captured_at: "2026-12-24T00:00:02Z", labels: [] },
              bytes: 1024,
              finalized: true,
              capture: { session_id: wireSession, capture_id: `cap-${captureSeq}`, data_revision: String(captureSeq) },
              owned: true,
              remote_session: true,
              imported: false,
              controlled_by_me: true,
              controller: { id: "c1", name: "Desktop" },
            },
          ],
          captures: [],
          clients: [{ id: "c1", name: "Desktop", online: true }],
          hardware_busy: [],
        });
      }
      throw new Error(`Unexpected request: ${path}`);
    },
  };

  const host = new RemoteRuntime(
    { client: { id: "c1", name: "Desktop" }, share_mode: "public_view", can_capture: true, can_edit: true },
    { hostId: "rh-recap", origin: "http://10.2.2.180:10532", hostLabel: "10.2.2.180:10532", transport, namespaced: true },
  );
  context.after(() => host.dispose());

  const uiSession = remoteSessionKey("rh-recap", wireSession);
  const uiDevice = remoteDeviceKey("rh-recap", wireDevice);

  // Capabilities preserve UI device namespace
  const caps = await host.capabilities(uiDevice);
  assert.equal(caps.device_id, uiDevice);

  const settings = {
    device_id: uiDevice,
    sample_rate_hz: 25_000_000,
    channel_count: 8,
    enabled_channels: [0, 1, 2, 3],
    duration_ms: 10,
    buffer_size_mb: 64,
    decode_cross: true,
    threshold_volts: 2.0,
    external_trigger_mode: "Close" as const,
    mode: "Stream" as const,
    trigger_enabled: false,
    trigger_channel: 0,
    trigger_kind: "Rising" as const,
    trigger_high_mask: 0,
    trigger_low_mask: 0,
    trigger_position_percent: 50,
    glitch_filter_enabled: false,
    clock_edge: false,
    trigger_out_enabled: false,
  };

  // Capture #1: sends raw wire session_id & device_id, returns UI-namespaced source_device
  const summary1 = await host.start(uiSession, settings, {}, []);
  assert.equal(summary1.metadata.source_device, uiDevice);
  assert.equal(captureRequests[0].session_id, wireSession);
  assert.equal(captureRequests[0].settings.device_id, wireDevice);
  assert.equal(captureRequests[0].replace, undefined);

  // Capture #2 in the SAME tab: sends replace with wire session_id & capture_id, preserves UI source_device
  const summary2 = await host.start(uiSession, { ...settings, device_id: summary1.metadata.source_device }, {}, []);
  assert.equal(summary2.metadata.source_device, uiDevice);
  assert.equal(captureRequests[1].session_id, wireSession);
  assert.equal(captureRequests[1].settings.device_id, wireDevice);
  assert.deepEqual(captureRequests[1].replace, {
    session_id: wireSession,
    capture_id: "cap-1",
    data_revision: "1",
  });

  // Subsequent list() also preserves UI-namespaced metadata.source_device and imported=false
  const listing = await host.list();
  assert.equal(listing.sessions[0].metadata.source_device, uiDevice);
  assert.equal(listing.sessions[0].imported, false);
});

