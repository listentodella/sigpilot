import { spawn, execFileSync } from "node:child_process";
import { access, mkdir, mkdtemp, readdir, readFile, writeFile, rm } from "node:fs/promises";
import { constants } from "node:fs";
import path from "node:path";
import net from "node:net";
import { networkInterfaces } from "node:os";
import assert from "node:assert/strict";

if (process.platform !== "linux") throw new Error("Use a Linux verification environment");
if (process.argv.includes("--local")) {
  const scope = (await readFile("/proc/self/cgroup", "utf8")).match(/^0::(\/.*)$/m)?.[1];
  if (!scope) throw new Error("Local verification requires a cgroup v2 scope");
  const [memory, swap, cpu] = await Promise.all(
    ["memory.max", "memory.swap.max", "cpu.max"].map((file) =>
      readFile(path.join("/sys/fs/cgroup", scope, file), "utf8"),
    ),
  );
  const [quota, period] = cpu.trim().split(/\s+/).map(Number);
  if (!(Number(memory) > 0 && Number(memory) <= 2 ** 31 && Number(swap) === 0 && quota > 0 && quota <= period))
    throw new Error("Local verification requires hard limits: 2 GiB RAM, zero swap, and one CPU");
} else if (!execFileSync("uname", ["-r"], { encoding: "utf8" }).includes("instabox")) {
  throw new Error("Use Instabox or --local in a resource-limited Linux scope");
}
const chromeExecutable = process.env.SIGPILOT_REMOTE_CHROME ?? "/usr/bin/chromium";
const artifacts = path.resolve(process.env.SIGPILOT_REMOTE_ARTIFACTS ?? ".verification");
await access(chromeExecutable, constants.X_OK);
await access("target/debug/examples/remote_gui_fixture", constants.X_OK);
await mkdir(artifacts, { recursive: true, mode: 0o700 });
const delay = (ms) => new Promise((r) => setTimeout(r, ms));
async function freePort() {
  const s = net.createServer();
  await new Promise((r) => s.listen(0, "127.0.0.1", r));
  const p = s.address().port;
  await new Promise((r) => s.close(r));
  return p;
}
const address = process.argv.includes("--lan")
  ? Object.values(networkInterfaces()).flat().find((nic) => nic && !nic.internal && nic.family === "IPv4")?.address
  : "127.0.0.1";
if (!address) throw new Error("LAN verification needs an IPv4 interface");
const dir = await mkdtemp(path.join(artifacts, "remote-browser-"));
const port = await freePort(),
  debugPort = await freePort();
const backends = [];
function startBackend(listenPort, directory, ...options) {
  const child = spawn(
    "target/debug/examples/remote_gui_fixture",
    [String(listenPort), directory, address, ...options],
    { stdio: ["ignore", "ignore", "pipe"] },
  );
  let errors = "";
  child.stderr.on("data", (chunk) => (errors += chunk.toString()));
  backends.push(child);
  return until(async () => {
    if (child.exitCode !== null || child.signalCode) throw new Error(errors || "Fixture exited");
    return JSON.parse(await readFile(path.join(directory, "setup.json"), "utf8"));
  }, "Rust server ready");
}
let chrome, ws;
let chromeErrors = "";
const report = { passed: false, checks: [] };
const pending = new Map();
let nextId = 0;
async function until(f, label, timeout = 15000) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try {
      const value = await f();
      if (value) return value;
    } catch (e) {
      last = e;
    }
    await delay(150);
  }
  throw new Error(`${label}: ${last?.message ?? "timed out"}`);
}
async function cdp(method, params = {}, sessionId) {
  const id = ++nextId;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`CDP timeout: ${method}`));
    }, 20000);
    pending.set(id, {
      resolve: (v) => {
        clearTimeout(timer);
        resolve(v);
      },
      reject: (e) => {
        clearTimeout(timer);
        reject(e);
      },
    });
    ws.send(
      JSON.stringify({
        id,
        method,
        params,
        ...(sessionId ? { sessionId } : {}),
      }),
    );
  });
}
async function evaluate(sessionId, expression) {
  const r = await cdp(
    "Runtime.evaluate",
    { expression, awaitPromise: true, returnByValue: true },
    sessionId,
  );
  if (r.exceptionDetails)
    throw new Error(
      r.exceptionDetails.exception?.description ?? r.exceptionDetails.text,
    );
  return r.result.value;
}
async function page(url, downloadPath) {
  const { browserContextId } = await cdp("Target.createBrowserContext");
  if (downloadPath) await cdp("Browser.setDownloadBehavior", { browserContextId, behavior: "allow", downloadPath });
  const { targetId } = await cdp("Target.createTarget", {
    url,
    browserContextId,
  });
  const { sessionId } = await cdp("Target.attachToTarget", {
    targetId,
    flatten: true,
  });
  await cdp("Page.enable", {}, sessionId);
  return sessionId;
}
const fill = (selector, value, index = 0) =>
  `(()=>{const e=document.querySelectorAll(${JSON.stringify(selector)})[${index}];if(!e)throw new Error('Missing input');Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e),'value').set.call(e,${JSON.stringify(value)});e.dispatchEvent(new Event('input',{bubbles:true}));})()`;
async function submitLogin(session, code, name) {
  await until(
    () =>
      evaluate(session, "document.querySelector('.remotePrimary')?.disabled===false"),
    "login loaded",
  );
  await evaluate(session, fill("input[name=browser-name]", name));
  await evaluate(session, fill("input[name=access-code]", code));
  await evaluate(
    session,
    "document.querySelector('.remoteLogin form').requestSubmit()",
  );
}
const railButtons = ".saleaeSidebarRoot .singleSwitcher";
const railButton = (name) => `[...document.querySelectorAll(${JSON.stringify(railButtons)})].find(button => button.getAttribute('aria-label').split(' (')[0]===${JSON.stringify(name)})`;
async function openPanel(session, name) {
  await evaluate(
    session,
    `(()=>{const button=${railButton(name)};if(button.getAttribute('aria-pressed')!=='true')button.click();})()`,
  );
}
async function newRecordingSession(session) {
  await evaluate(session, "document.querySelector('.newSessionButton').click()");
  await evaluate(session, "document.querySelector('.newSessionPopover .deviceMenuRow').click()");
  await until(() => evaluate(session, "document.querySelector('.sessionTab.active input') && document.querySelector('.saleaeCaptureButton')?.disabled===false"), "desktop recording tab ready");
}
async function openAnalyzerLibrary(session) {
  await until(() => evaluate(session, "document.querySelector('.analyzersSelectorSection .sidebarCircleButton')?.disabled===false"), "analyzer library ready");
  await evaluate(session, "document.querySelector('.analyzersSelectorSection .sidebarCircleButton').click()");
  await until(() => evaluate(session, "!!document.querySelector('.analyzerLibrarySearch input')"), "shared library open");
}
async function chooseAnalyzer(session, name) {
  await evaluate(session, fill(".analyzerLibrarySearch input", name));
  const choice = `[...document.querySelectorAll('.analyzerLibraryProtocols button')].find(button=>button.querySelector('span').textContent===${JSON.stringify(name)})`;
  await until(() => evaluate(session, `!!(${choice})`), `${name} appears in library search`);
  await evaluate(session, `(${choice}).click()`);
  await until(() => evaluate(session, `document.querySelector('.analyzerSettingsDialog h2')?.textContent===${JSON.stringify(name)}`), `${name} shared settings open`);
}
async function chooseTheme(session, theme) {
  await evaluate(session, "document.querySelector('[data-testid=sidebar-preferences]').click()");
  await evaluate(session, `(()=>{const select=document.querySelector('.preferencesDialog [data-testid=theme-settings] select');select.value=${JSON.stringify(theme)};select.dispatchEvent(new Event('change',{bubbles:true}));})()`);
}
async function screenshot(session, name) {
  const shot = await cdp("Page.captureScreenshot", { format: "png", captureBeyondViewport: false }, session);
  await writeFile(path.join(artifacts, name), Buffer.from(shot.data, "base64"));
}
const markerNotes = "[...document.querySelectorAll('.timingMarkerList .timingMarkerNote')].map(note=>note.title)";
async function point(session, selector, fraction, offset = 5, button = "left") {
  const { x, y } = await evaluate(session, `(()=>{
    const rect=document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect();
    return {x:rect.left+rect.width*${fraction},y:rect.top+${offset}};
  })()`);
  await cdp("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }, session);
  await cdp("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button, clickCount: 1 }, session);
  await cdp("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button, clickCount: 1 }, session);
}
async function editMarker(session, row, note) {
  await evaluate(session, `(${row}).querySelector('.timingMarkerItemActions button:last-child').click()`);
  await evaluate(session, "[...document.querySelectorAll('.timingMarkerItemMenu button')].find(button=>button.textContent==='Edit').click()");
  await until(() => evaluate(session, "!!document.querySelector('.sidebarTimingMarkerEditPopup textarea')"), "desktop marker editor open");
  await evaluate(session, fill(".sidebarTimingMarkerEditPopup textarea", note));
  await evaluate(session, "document.querySelector('.sidebarTimingMarkerEditPopup .timingMarkerEditSave').click()");
  await until(() => evaluate(session, `${markerNotes}.includes(${JSON.stringify(note)})`), "shared marker note saved");
}
try {
  const setup = await startBackend(port, dir);
  const affinity = (await readFile("/proc/self/status", "utf8")).match(
    /^Cpus_allowed_list:\s*(\d+)/m,
  )[1];
  chrome = spawn(
    "/usr/bin/taskset",
    [
      "-c",
      affinity,
      chromeExecutable,
      "--headless=new",
      "--no-sandbox",
      "--no-zygote",
      "--disable-gpu",
      "--in-process-gpu",
      "--enable-features=NetworkServiceInProcess,NetworkServiceInProcess2",
      "--disable-features=AudioServiceOutOfProcess,MediaRouter,OptimizationHints",
      "--disable-webgl",
      "--disable-software-rasterizer",
      "--disable-dev-shm-usage",
      "--disable-background-networking",
      "--disable-extensions",
      "--disable-sync",
      "--disable-breakpad",
      "--num-raster-threads=1",
      "--js-flags=--single-threaded",
      "--renderer-process-limit=2",
      `--remote-debugging-port=${debugPort}`,
      `--user-data-dir=${path.join(dir, "chromium")}`,
      "--window-size=1440,1000",
      "about:blank",
    ],
    { stdio: ["ignore", "ignore", "pipe"] },
  );
  chrome.stderr.on("data", (b) => (chromeErrors += b.toString()));
  const version = await until(async () => {
    const r = await fetch(`http://127.0.0.1:${debugPort}/json/version`);
    return r.json();
  }, "Chromium ready");
  ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((r, j) => {
    ws.addEventListener("open", r, { once: true });
    ws.addEventListener("error", j, { once: true });
  });
  ws.addEventListener("message", (e) => {
    const v = JSON.parse(e.data);
    const p = pending.get(v.id);
    if (p) {
      pending.delete(v.id);
      if (v.error) p.reject(new Error(JSON.stringify(v.error)));
      else p.resolve(v.result);
    }
  });
  for (const target of (await cdp("Target.getTargets")).targetInfos)
    if (target.type === "page")
      await cdp("Target.closeTarget", { targetId: target.targetId });
  const downloadPath = path.join(dir, "downloads");
  const a = await page(`http://${address}:${port}`, downloadPath),
    b = await page(`http://${address}:${port}`);
  await submitLogin(a, setup.access_code, "Operator");
  await until(() => evaluate(a, "!!document.querySelector('.waveformCanvasHost canvas')"), "shared desktop waveform");
  await submitLogin(b, setup.access_code, "Second browser");
  await until(() => evaluate(b, "!!document.querySelector('.remoteLogin [role=alert]')"), "second browser rejected");
  assert.equal(await evaluate(b, "fetch('/api/v1/sessions').then(response=>response.status)"), 401);
  const firstClient = await evaluate(a, "fetch('/api/v1/connection').then(response=>response.json()).then(value=>value.client.id)");
  await cdp("Page.reload", {}, a);
  await until(() => evaluate(a, "!!document.querySelector('.waveformCanvasHost canvas')"), "cookie restores the shared workbench");
  assert.equal(await evaluate(a, "fetch('/api/v1/connection').then(response=>response.json()).then(value=>value.client.id)"), firstClient);
  report.checks.push("Exactly one browser; reload reuses the grant; a second login cannot displace it");

  for (const selector of [".sessionTabs", ".saleaeToolbarWrapper", ".timingMarkerStage", ".horizontalScrollBar", ".saleaeSidebarRoot"]) {
    assert.equal(await evaluate(a, `!!document.querySelector(${JSON.stringify(selector)})`), true, selector);
  }
  assert.equal(await evaluate(a, "!!document.querySelector('.remoteWorkbench,.remoteJob,.remoteViewToolbar,.remoteCaptureBar')"), false);
  for (const panel of ["Device Settings", "Analyzers", "Measurements", "Timing Markers", "Notes", "Advanced"]) {
    await openPanel(a, panel);
    await until(() => evaluate(a, `(${railButton(panel)})?.getAttribute('aria-pressed')==='true'`), panel);
  }
  assert.equal(await evaluate(a, "!!document.querySelector('#advanced-showGridLines') && !document.querySelector('#advanced-logDefaultLevel')"), true);
  await chooseTheme(a, "lab-light");
  await until(() => evaluate(a, "document.documentElement.dataset.theme==='lab-light'"), "desktop theme selection");
  await evaluate(a, "document.querySelector('.preferencesDialog header button').click()");
  report.checks.push("Desktop tabs, toolbar, sidebar, preferences and graph without remote-only controls or job rows");

  await openPanel(a, "Notes");
  await evaluate(a, fill(".sessionTab.active input", "Shared demo capture"));
  await evaluate(a, fill(".captureNotesTextArea", "Shared browser note"));
  await evaluate(a, `document.querySelector('.channelRow[data-channel-index="0"]').dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))`);
  await until(() => evaluate(a, "!!document.querySelector('.channelNameInput')"), "desktop channel rename editor");
  await evaluate(a, fill(".channelNameInput", "Serial RX"));
  await evaluate(a, "document.querySelector('.channelNameInput').dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', bubbles:true}))");
  await until(() => evaluate(a, "fetch('/api/v1/sessions/demo/snapshot').then(response=>response.json()).then(value=>value.presentation?.value?.name==='Shared demo capture' && value.presentation.value.notes==='Shared browser note' && value.presentation.value.layout.labels[0]==='Serial RX')"), "session name, notes and channel label reach the shared capture");
  await cdp("Page.reload", {}, a);
  await until(() => evaluate(a, "document.querySelector('.sessionTab.active input')?.value==='Shared demo capture'"), "shared capture name survives reload");
  await openPanel(a, "Notes");
  assert.equal(await evaluate(a, "document.querySelector('.captureNotesTextArea')?.value"), "Shared browser note");
  assert.equal(await evaluate(a, `document.querySelector('.channelRow[data-channel-index="0"] strong')?.textContent`), "Serial RX");
  report.checks.push("Session name, notes and channel label are shared and restored on reload");

  await openPanel(a, "Timing Markers");
  await point(a, ".timingMarkerClickZone", 0.37);
  await until(() => evaluate(a, "document.querySelectorAll('.timingMarkerBaseItem').length===1 && !document.querySelector('.timingMarkerStage.placing')"), "ruler click immediately commits a single marker");
  await editMarker(a, "document.querySelector('.timingMarkerBaseItem')", "Ruler marker");
  await evaluate(a, "document.querySelector('button[aria-label=\"Add timing marker\"]').click()");
  await until(() => evaluate(a, "!!document.querySelector('.markerAddPopover')"), "timing marker menu");
  await evaluate(a, "document.querySelector('.markerAddPopover button:first-child').click()");
  await until(() => evaluate(a, "!!document.querySelector('.timingMarkerStage.placing')"), "pair placement");
  await point(a, ".waveformCanvasHost", 0.20, 25);
  await point(a, ".waveformCanvasHost", 0.66, 25);
  await until(() => evaluate(a, "fetch('/api/v1/sessions/demo/snapshot').then(response=>response.json()).then(value=>value.annotations.some(item=>item.kind==='timing_pair' && BigInt(item.end_sample)>BigInt(item.sample)))"), "two graph clicks create a timing pair in the host");
  await screenshot(a, "remote-desktop-markers.png");
  report.checks.push("Ruler click commits immediately; marker notes and pair placement use desktop interactions");

  await point(a, ".waveformCanvasHost", 0.55, 30, "right");
  await until(() => evaluate(a, "!!document.querySelector('.channelContextMenu')"), "desktop graph context menu");
  await evaluate(a, "[...document.querySelectorAll('.channelContextMenu button')].find(button=>button.textContent.includes('Add waveform annotation')).click()");
  await until(() => evaluate(a, "!!document.querySelector('[data-testid=annotation-editor]')"), "waveform annotation editor");
  await evaluate(a, fill('[data-testid=annotation-editor] input:not([type])', 'Verified capture edge'));
  await evaluate(a, "document.querySelector('[data-testid=annotation-editor] form').requestSubmit()");
  await until(() => evaluate(a, "fetch('/api/v1/sessions/demo/snapshot').then(response=>response.json()).then(value=>value.annotations.some(item=>item.kind==='channel_annotation' && item.title==='Verified capture edge'))"), "graph annotation persisted on host");
  await until(() => evaluate(a, "!document.querySelector('[data-testid=annotation-editor]')"), "desktop annotation editor finished saving");
  await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: "z", code: "KeyZ", modifiers: 2 }, a);
  await cdp("Input.dispatchKeyEvent", { type: "keyUp", key: "z", code: "KeyZ", modifiers: 2 }, a);
  await until(() => evaluate(a, "fetch('/api/v1/sessions/demo/snapshot').then(response=>response.json()).then(value=>!value.annotations.some(item=>item.kind==='channel_annotation'))"), "desktop undo shortcut removes the annotation");
  report.checks.push("Waveform context menu, annotation editor and Ctrl+Z operate on the host capture");

  await openPanel(a, "Measurements");
  await evaluate(a, "document.querySelector('.measurementAddMenu .sidebarCircleButton').click()");
  await evaluate(a, "document.querySelector('.measurementAddPopover button').click()");
  await until(() => evaluate(a, "document.querySelector('.window-status')?.textContent.includes('Click and drag over a channel')"), "desktop range placement mode");
  await point(a, ".waveformCanvasHost", 0.20, 25);
  await point(a, ".waveformCanvasHost", 0.70, 25);
  await until(() => evaluate(a, "!!document.querySelector('.rangeBand') && /\\d/.test(document.querySelector('.rangeDeltaValue')?.textContent ?? '')"), "desktop range overlay and host-calculated duration");
  await screenshot(a, "remote-desktop-measurements.png");
  report.checks.push("Desktop range placement measures a digital channel on the host");

  await openPanel(a, "Analyzers");
  await openAnalyzerLibrary(a);
  await chooseAnalyzer(a, "Async Serial");
  await evaluate(a, fill(".analyzerSettingsDialog input[type=number]", "100000"));
  await evaluate(a, "document.querySelector('.analyzerDialogFooter .primary').click()");
  await until(() => evaluate(a, "fetch('/api/v1/sessions/demo/snapshot').then(response=>response.json()).then(value=>value.analyzers.some(item=>item.metadata.decode_settings?.protocol==='Uart'))"), "shared analyzer configuration reaches the host");
  await until(() => evaluate(a, "Number(document.querySelector('.analyzerBubbleStrip')?.dataset.bubbleCount)>0"), "host decoded analyzer bubble rendered in desktop view");
  await until(() => evaluate(a, "!!document.querySelector('.analyzerDataTable .decode-row')"), "desktop analyzer table renders decoded rows");
  await evaluate(a, `(() => {
    const fetchHost = window.fetch;
    window.verificationBusyResponses = 0;
    window.fetch = (url, options) => {
      if (typeof url === 'string' && url.endsWith('/analysis/query') && options?.body?.includes('not-present-in-any-frame')) {
        window.fetch = fetchHost;
        window.verificationBusyResponses += 1;
        return Promise.resolve(new Response(JSON.stringify({ error: 'Host is decoding; retry shortly' }), { status: 429 }));
      }
      return fetchHost(url, options);
    };
  })()`);
  await evaluate(a, fill(".analyzerSearchField input", "not-present-in-any-frame"));
  await until(() => evaluate(a, "document.querySelector('.analyzerDataTable .empty-result')?.textContent==='No matching frames'"), "desktop result search filters host-decoded rows");
  assert.equal(await evaluate(a, "window.verificationBusyResponses"), 1);
  assert.equal(await evaluate(a, "document.querySelector('.window-status').textContent.includes('Host is decoding')"), false);
  await evaluate(a, fill(".analyzerSearchField input", ""));
  await until(() => evaluate(a, "!!document.querySelector('.analyzerDataTable .decode-row')"), "clearing result search restores rows");
  await screenshot(a, "remote-desktop-analysis.png");
  report.checks.push("Desktop analyzer library, bubbles and table search use the host decoder and recover from temporary contention");
  for (const [format, separator] of [["csv", ","], ["txt", "\t"]]) {
    await evaluate(a, "document.querySelector('.analyzerKebabButton').click()");
    const exportButton = `[...document.querySelectorAll('.activeAnalyzerMenu button')].find(button => button.textContent.trim() === 'Export ${format.toUpperCase()}')`;
    await until(() => evaluate(a, `(${exportButton})?.disabled === false`), `${format} analyzer export enabled`);
    await evaluate(a, `(${exportButton}).click()`);
    const text = await until(async () => {
      const filename = (await readdir(downloadPath)).find((file) => file.endsWith(`.${format}`));
      return filename && readFile(path.join(downloadPath, filename), "utf8");
    }, `analyzer ${format} download`);
    const [header, firstFrame] = text.split("\n");
    assert.deepEqual(header.split(separator).slice(0, 5), ["Frame", "Type", "Start", "Duration", "Label"]);
    assert.equal(firstFrame.split(separator)[0], "1");
  }
  report.checks.push("Desktop analyzer menu downloads CSV and TXT containing decoded frames");

  const native = await evaluate(a, "fetch('/api/v1/analyzers/catalog').then(response=>response.json()).then(catalog=>catalog.some(entry=>entry.id==='saleae:can'))");
  if (process.env.SIGPILOT_REMOTE_REQUIRE_NATIVE === "1") assert.equal(native, true, "Saleae native CAN was not advertised");
  if (native) {
    const index = await evaluate(a, "fetch('/api/v1/sessions').then(response=>response.json()).then(value=>value.sessions.findIndex(session=>session.id==='native-can'))");
    assert(index >= 0);
    await evaluate(a, `document.querySelectorAll('.sessionTab')[${index}].click()`);
    await openAnalyzerLibrary(a);
    await evaluate(a, "[...document.querySelectorAll('.analyzerLibrarySources button')].find(button=>button.innerText.includes('Saleae Native')).click()");
    await until(() => evaluate(a, "document.querySelector('.analyzerLibraryProtocols').textContent.includes('JTAG')"), "native library displays CAN and JTAG");
    await chooseAnalyzer(a, "CAN");
    await evaluate(a, fill(".analyzerSettingsDialog input[type=number]", "100000"));
    await evaluate(a, `window.originalFetch = window.fetch; window.fetch = (url, options) => {
      if (String(url).endsWith('/analysis/configuration')) window.lastConfiguration = JSON.parse(options.body);
      return window.originalFetch(url, options);
    }`);
    await evaluate(a, "document.querySelector('.analyzerDialogFooter .primary').click()");
    try {
      await until(() => evaluate(a, "Number(document.querySelector('.analyzerBubbleStrip')?.dataset.bubbleCount)>0"), "native CAN waveform analyzer rendered");
    } catch (error) {
      report.nativeState = await evaluate(a, `Promise.all([
        document.querySelector('.window-status')?.innerText,
        document.querySelector('.analyzerSettingsDialog')?.innerText,
        fetch('/api/v1/sessions/native-can/snapshot').then(response=>response.json()),
        document.querySelector('.analyzerDataTable')?.innerText.slice(0, 1200),
        window.lastConfiguration,
        fetch('/api/v1/analyzers/catalog').then(response=>response.json()).then(entries=>entries.find(entry=>entry.id==='saleae:can')),
      ])`);
      throw error;
    }
    await screenshot(a, "remote-desktop-can.png");
    report.checks.push("Host Saleae Native catalog and CAN decode render through the desktop workbench");
  }

  await newRecordingSession(a);
  await openPanel(a, "Device Settings");
  const triggerMode = "[...document.querySelectorAll('.modeButtonGroup button')].find(button=>button.textContent==='Trigger')";
  assert.equal(await evaluate(a, `(${triggerMode})?.disabled`), false);
  await evaluate(a, `(${triggerMode}).click()`);
  await until(() => evaluate(a, `(${triggerMode})?.classList.contains('active')`), "desktop trigger mode can be configured remotely");
  await evaluate(a, "[...document.querySelectorAll('.modeButtonGroup button')].find(button=>button.textContent==='Timer').click()");
  await evaluate(a, "document.querySelector('.saleaeCaptureButton').click()");
  await until(() => evaluate(a, "document.querySelector('.window-status').innerText.includes('Capture complete') && !!document.querySelector('.waveformCanvasHost canvas')"), "desktop capture completes");
  assert.equal(await evaluate(a, "!!document.querySelector('.remoteJob')"), false);
  report.checks.push("Desktop New Session and Start acquire real fixture data without a completed-job row");

  const filename = "verified-workbench.pxl";
  const capturePath = path.join(downloadPath, filename);
  const ownedBeforeImport = await evaluate(a, "fetch('/api/v1/sessions').then(response=>response.json()).then(value=>value.sessions.filter(session=>session.owned).length)");
  await openPanel(a, "Notes");
  await evaluate(a, fill(".captureNotesTextArea", "Note included in the saved project"));
  await evaluate(a, `document.querySelector('button[title="Save capture"]').click()`);
  await until(() => evaluate(a, "!!document.querySelector('.captureSaveDialog input[name=filename]')"), "capture format dialog");
  await evaluate(a, fill(".captureSaveDialog input[name=filename]", filename));
  await screenshot(a, "remote-save-formats.png");
  await evaluate(a, "document.querySelector('.captureSaveDialog').requestSubmit()");
  const saved = await until(() => readFile(capturePath), "PXL download via the desktop Save button");
  assert.equal(saved.readUInt32LE(0), 0x04034b50);
  for (const format of ["sr", "vcd"]) {
    await evaluate(a, `document.querySelector('button[title="Save capture"]').click()`);
    await until(() => evaluate(a, "!!document.querySelector('.captureSaveDialog select[name=format]')"), `${format} save dialog`);
    await evaluate(a, fill(".captureSaveDialog input[name=filename]", `verified-workbench-${format}`));
    await evaluate(a, `(()=>{const select=document.querySelector('.captureSaveDialog select');select.value=${JSON.stringify(format)};select.dispatchEvent(new Event('change',{bubbles:true}));})()`);
    await evaluate(a, "document.querySelector('.captureSaveDialog').requestSubmit()");
    const exported = await until(() => readFile(path.join(downloadPath, `verified-workbench-${format}.${format}`)), `${format} download`);
    if (format === "sr") assert.equal(exported.readUInt32LE(0), 0x04034b50);
    else assert.match(exported.toString("utf8", 0, 512), /\$(date|timescale|version)/);
  }
  report.checks.push("The save dialog downloads PXL, SR, and VCD in the requested formats");
  await cdp("Page.setInterceptFileChooserDialog", { enabled: true }, a);
  await evaluate(a, "document.querySelector('button[title=\"Open capture\"]').click()");
  const { root } = await cdp("DOM.getDocument", {}, a);
  const { nodeId } = await cdp("DOM.querySelector", { nodeId: root.nodeId, selector: "input[type=file]" }, a);
  assert(nodeId > 0, "desktop Open button creates a browser file picker");
  await cdp("DOM.setFileInputFiles", { nodeId, files: [capturePath] }, a);
  await until(() => evaluate(a, `fetch('/api/v1/sessions').then(response=>response.json()).then(value=>value.sessions.filter(session=>session.owned).length===${ownedBeforeImport + 1})`), "PXL Open creates a new host capture");
  await until(() => evaluate(a, "document.querySelector('.sessionTab.active input')?.value==='verified-workbench' && !!document.querySelector('.waveformCanvasHost canvas')"), "downloaded capture reopens in the desktop workbench");
  await openPanel(a, "Notes");
  assert.equal(await evaluate(a, "document.querySelector('.captureNotesTextArea')?.value"), "Note included in the saved project");
  report.checks.push("Desktop Save and Open download and reopen a PXL file with its notes through the browser");
  await evaluate(a, `(() => {
    const contents = Uint8Array.from(atob(${JSON.stringify(saved.toString("base64"))}), character => character.charCodeAt(0));
    const transfer = new DataTransfer();
    transfer.items.add(new File([contents], 'dragged-verified.pxl'));
    document.querySelector('.logic-root').dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: transfer }));
  })()`);
  await until(() => evaluate(a, "document.querySelector('.sessionTab.active input')?.value==='dragged-verified' && !!document.querySelector('.waveformCanvasHost canvas')"), "drag and drop opens a new project tab");
  report.checks.push("Dropping a PXL project opens it in the shared workbench");

  await evaluate(a, "document.querySelector('button[title=Disconnect]').click()");
  await until(() => evaluate(a, "!!document.querySelector('.remoteLogin')"), "first browser disconnected");
  await submitLogin(b, setup.access_code, "Replacement operator");
  await until(() => evaluate(b, "!!document.querySelector('.waveformCanvasHost canvas')"), "second browser can now connect");
  assert.equal(await evaluate(a, "fetch('/api/v1/sessions').then(response=>response.status)"), 401);
  await writeFile(path.join(dir, "revoke-all"), "1");
  await until(() => evaluate(b, "!!document.querySelector('.remoteLogin')"), "revocation returns to login");
  report.checks.push("Logout hands off control; the old cookie cannot read and host revocation returns to login");

  const publicDir = path.join(dir, "public-view");
  const publicSetup = await startBackend(await freePort(), publicDir, "--public-view");
  assert.equal(publicSetup.access_code, null);
  const viewer = await page(publicSetup.settings.public_url);
  const waveformReady = "!!document.querySelector('.waveformCanvasHost canvas')";
  await until(() => evaluate(viewer, waveformReady), "public share opens directly into the workbench");
  assert.equal(await evaluate(viewer, "!!document.querySelector('.remoteLogin,input[name=access-code]')"), false);
  await openPanel(viewer, "Notes");
  await until(() => evaluate(viewer, "document.querySelector('.captureNotesTextArea')?.readOnly"), "public capture notes are read-only");
  await screenshot(viewer, "remote-public-view.png");
  report.checks.push("The public link opens the desktop workbench without a name, code, or sign-in and shows read-only notes");

  const waiting = await page(publicSetup.settings.public_url);
  await until(() => evaluate(waiting, "!!document.querySelector('.remoteLogin [role=alert]')"), "public share also has one slot");
  assert.equal(await evaluate(waiting, "!!document.querySelector('.remoteLogin input')"), false);
  assert.equal(await evaluate(waiting, "fetch('/api/v1/sessions').then(response=>response.status)"), 401);
  const readClient = "fetch('/api/v1/connection').then(response=>response.json()).then(value=>value.client.id)";
  const viewerId = await evaluate(viewer, readClient);
  await cdp("Page.reload", {}, viewer);
  await until(() => evaluate(viewer, waveformReady), "reload restores the public viewer");
  assert.equal(await evaluate(viewer, readClient), viewerId);
  await evaluate(viewer, "document.querySelector('button[title=Disconnect]').click()");
  await until(() => evaluate(viewer, "!!document.querySelector('.remoteLogin')"), "viewer releases the slot");
  await evaluate(waiting, "document.querySelector('.remoteLogin form').requestSubmit()");
  await until(() => evaluate(waiting, waveformReady), "another browser can now view");
  await writeFile(path.join(publicDir, "revoke-all"), "1");
  await until(() => evaluate(waiting, "!!document.querySelector('.remoteLogin [role=alert]')"), "public viewer can be disconnected on the host");
  assert.equal(await evaluate(waiting, "fetch('/api/v1/sessions').then(response=>response.status)"), 401);
  report.checks.push("Public sharing preserves the slot on reload, hands it off on disconnect, and respects host revocation");

  const publicEditorSetup = await startBackend(await freePort(), path.join(dir, "public-edit"), "--public-edit");
  assert.equal(publicEditorSetup.access_code, null);
  const publicEditor = await page(publicEditorSetup.settings.public_url);
  await until(() => evaluate(publicEditor, waveformReady), "editor link opens without signing in");
  assert.equal(await evaluate(publicEditor, "!!document.querySelector('.remoteLogin,input[name=access-code]')"), false);
  const permissions = await evaluate(publicEditor, "fetch('/api/v1/connection').then(response=>response.json()).then(({can_edit,can_capture})=>({can_edit,can_capture}))");
  assert.deepEqual(permissions, { can_edit: true, can_capture: false });
  await openPanel(publicEditor, "Notes");
  await until(() => evaluate(publicEditor, "document.querySelector('.captureNotesTextArea')?.readOnly===false"), "public capture notes are editable when granted");
  await evaluate(publicEditor, fill(".captureNotesTextArea", "Edited from the public link"));
  await until(() => evaluate(publicEditor, "fetch('/api/v1/sessions/demo/snapshot').then(response=>response.json()).then(value=>value.presentation?.value.notes==='Edited from the public link')"), "public editor updates the host capture notes");
  await cdp("Page.reload", {}, publicEditor);
  await until(() => evaluate(publicEditor, waveformReady), "public editor reconnects on reload");
  await openPanel(publicEditor, "Notes");
  await until(() => evaluate(publicEditor, "document.querySelector('.captureNotesTextArea')?.value==='Edited from the public link'"), "public editor restores the host notes after reload");
  await screenshot(publicEditor, "remote-public-editor.png");
  report.checks.push("A host can grant edit permission to the public link: anonymous edits persist without enabling device control");

  const publicControlSetup = await startBackend(await freePort(), path.join(dir, "public-control"), "--public-control");
  assert.equal(publicControlSetup.access_code, null);
  const publicOperator = await page(publicControlSetup.settings.public_url);
  await until(() => evaluate(publicOperator, waveformReady), "public recording link opens without signing in");
  assert.equal(await evaluate(publicOperator, "document.querySelector('.saleaeCaptureButton')?.disabled"), true, "host's initial capture cannot be overwritten");
  await newRecordingSession(publicOperator);
  await openPanel(publicOperator, "Device Settings");
  const timerMode = "[...document.querySelectorAll('.modeButtonGroup button')].find(button=>button.textContent==='Timer')";
  await until(() => evaluate(publicOperator, `(${timerMode})?.disabled===false`), "public device settings can be edited when granted");
  await evaluate(publicOperator, `(${timerMode}).click()`);
  await evaluate(publicOperator, fill(".modeButtonGroup + label input", "17"));
  await evaluate(publicOperator, "document.querySelector('.saleaeCaptureButton').click()");
  await until(() => evaluate(publicOperator, "fetch('/api/v1/sessions').then(response=>response.json()).then(value=>value.sessions.some(session=>session.owned && session.finalized))"), "public browser finishes a new Demo capture");
  await until(() => evaluate(publicOperator, waveformReady), "public browser displays the recorded waveform");
  await screenshot(publicOperator, "remote-public-recording.png");
  report.checks.push("With a separate host grant, the public browser changes device settings and records a new Demo capture without signing in");
  await cdp("Page.reload", {}, publicOperator);
  await until(() => evaluate(publicOperator, "document.querySelectorAll('.sessionTab').length >= 2"), "recorded tab restored");
  const recordedIndex = await evaluate(publicOperator, "fetch('/api/v1/sessions').then(response=>response.json()).then(value=>value.sessions.findIndex(session=>session.owned))");
  assert(recordedIndex >= 0);
  await until(() => evaluate(publicOperator, `!!document.querySelectorAll('.sessionTab')[${recordedIndex}]`), "owned tab ready");
  await evaluate(publicOperator, `document.querySelectorAll('.sessionTab')[${recordedIndex}].click()`);
  await openPanel(publicOperator, "Device Settings");
  await until(() => evaluate(publicOperator, `(${timerMode})?.classList.contains('active') && document.querySelector('.modeButtonGroup + label input')?.value==='17'`), "recording mode and duration after reconnect");
  report.checks.push("Reload restores the recording browser's Timer mode and duration");
  report.passed = true;
} catch (e) {
  report.error = e.stack;
  report.chromium = chromeErrors.slice(-5000);
} finally {
  ws?.close();
  chrome?.kill("SIGTERM");
  for (const child of backends) child.kill("SIGTERM");
  await delay(250);
  if (chrome?.exitCode === null) chrome.kill("SIGKILL");
  for (const child of backends) if (child.exitCode === null) child.kill("SIGKILL");
  await rm(dir, { recursive: true, force: true });
  await writeFile(
    path.join(artifacts, "remote-browser-report.json"),
    JSON.stringify(report, null, 2) + "\n",
  );
  console.log(JSON.stringify(report));
}
if (!report.passed) process.exitCode = 1;
