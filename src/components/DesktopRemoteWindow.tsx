import { Globe } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import App from "../App";
import {
  closeDesktopRemoteHost,
  createDesktopRemoteTransport,
  openDesktopRemoteHost,
  readSavedRemoteDisplayName,
  RemoteError,
  remoteJsonWithTransport,
  saveRecentRemoteHost,
  saveRemoteDisplayName,
  type DesktopRemoteHostHandle,
  type RemoteConnection,
  type RemoteConnectionProbe,
  type RemoteShareMode,
  type RemoteTransport,
} from "../lib/remote";
import { RemoteRuntime } from "../lib/remoteRuntime";
import { WorkbenchWindowBar } from "./WorkbenchChrome";

interface DesktopRemoteWindowProps {
  initialUrl: string;
}

export function DesktopRemoteWindow({ initialUrl }: DesktopRemoteWindowProps) {
  const { t, i18n } = useTranslation("remote");
  const [targetUrl, setTargetUrl] = useState(initialUrl);
  const [urlDraft, setUrlDraft] = useState(initialUrl);
  const [editingUrl, setEditingUrl] = useState(false);
  const [runtime, setRuntime] = useState<RemoteRuntime | null>(null);
  const [shareMode, setShareMode] = useState<RemoteShareMode | null>(null);
  const [hostLabel, setHostLabel] = useState(initialUrl.replace(/^https?:\/\//, ""));
  const [attempt, setAttempt] = useState(0);
  const [code, setCode] = useState("");
  const [name, setName] = useState(() => readSavedRemoteDisplayName() || "SigPilot Desktop");
  const [busy, setBusy] = useState(true);
  const [online, setOnline] = useState(true);
  const [error, setError] = useState("");
  const pendingHandleRef = useRef<{ handle: DesktopRemoteHostHandle; transport: RemoteTransport } | null>(null);

  useEffect(() => {
    document.title = `SigPilot Remote · ${hostLabel}`;
  }, [hostLabel]);

  useEffect(() => {
    let cancelled = false;
    const controller = new AbortController();
    const { signal } = controller;

    async function connect() {
      setBusy(true);
      setError("");
      let opened: DesktopRemoteHostHandle | null = null;
      try {
        if (pendingHandleRef.current) {
          await closeDesktopRemoteHost(pendingHandleRef.current.handle.host_id).catch(() => undefined);
          pendingHandleRef.current = null;
        }
        opened = await openDesktopRemoteHost(targetUrl);
        if (cancelled) {
          await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
          return;
        }
        setHostLabel(opened.host_label);
        const transport = createDesktopRemoteTransport(opened.host_id);
        const existing = await remoteJsonWithTransport<RemoteConnectionProbe>(
          transport,
          "/connection",
          undefined,
          signal,
        );
        if (cancelled) {
          await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
          return;
        }
        setShareMode(existing.share_mode);
        const savedName = readSavedRemoteDisplayName() || "SigPilot Desktop";
        const connection =
          existing.client === null
            ? await remoteJsonWithTransport<RemoteConnection>(
                transport,
                "/connection",
                { name: savedName },
                signal,
              )
            : existing;
        if (cancelled) {
          await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
          return;
        }
        saveRecentRemoteHost(opened.origin, opened.host_label);
        setOnline(true);
        setRuntime(
          new RemoteRuntime(connection, {
            hostId: opened.host_id,
            origin: opened.origin,
            hostLabel: opened.host_label,
            transport,
            namespaced: false,
          }),
        );
        opened = null;
      } catch (err) {
        if (cancelled) {
          if (opened) await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
          return;
        }
        if (err instanceof RemoteError && err.status === 401 && opened) {
          pendingHandleRef.current = {
            handle: opened,
            transport: createDesktopRemoteTransport(opened.host_id),
          };
          opened = null;
          setShareMode("protected");
        } else {
          if (opened) await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
          setError(
            err instanceof RemoteError && err.status === 409
              ? i18n.t("remote:browserOccupied")
              : err instanceof Error
                ? err.message
                : String(err),
          );
        }
      } finally {
        if (!cancelled) setBusy(false);
      }
    }

    void connect();
    return () => {
      cancelled = true;
      controller.abort();
      if (pendingHandleRef.current) {
        void closeDesktopRemoteHost(pendingHandleRef.current.handle.host_id).catch(() => undefined);
        pendingHandleRef.current = null;
      }
    };
  }, [targetUrl, attempt, i18n]);

  useEffect(() => {
    if (!runtime) return;
    void runtime.poll(setOnline, () => {
      setError(t("authorizationEnded"));
      setRuntime(null);
    });
    return () => runtime.dispose();
  }, [runtime, t]);

  async function login() {
    setBusy(true);
    setError("");
    let opened: DesktopRemoteHostHandle | null = null;
    try {
      let transport: RemoteTransport;
      if (pendingHandleRef.current) {
        opened = pendingHandleRef.current.handle;
        transport = pendingHandleRef.current.transport;
        pendingHandleRef.current = null;
      } else {
        opened = await openDesktopRemoteHost(targetUrl);
        transport = createDesktopRemoteTransport(opened.host_id);
      }
      const trimmedName = name.trim() || "SigPilot Desktop";
      const connection = await remoteJsonWithTransport<RemoteConnection>(transport, "/login", {
        code: code.trim(),
        name: trimmedName,
      });
      saveRemoteDisplayName(trimmedName);
      saveRecentRemoteHost(opened.origin, opened.host_label);
      setHostLabel(opened.host_label);
      setOnline(true);
      setCode("");
      setRuntime(
        new RemoteRuntime(connection, {
          hostId: opened.host_id,
          origin: opened.origin,
          hostLabel: opened.host_label,
          transport,
          namespaced: false,
        }),
      );
      opened = null;
    } catch (err) {
      if (opened) {
        pendingHandleRef.current = {
          handle: opened,
          transport: createDesktopRemoteTransport(opened.host_id),
        };
      }
      setError(
        err instanceof RemoteError && err.status === 409
          ? t("browserOccupied")
          : err instanceof Error
            ? err.message
            : String(err),
      );
    } finally {
      setBusy(false);
    }
  }

  async function logout() {
    try {
      await runtime?.request("/logout", {});
      setError("");
      setRuntime(null);
    } catch (err) {
      if (err instanceof RemoteError && err.status === 401) setRuntime(null);
      else setOnline(false);
    }
  }

  function reconnect() {
    setBusy(true);
    setError("");
    setAttempt((current) => current + 1);
  }

  if (runtime) {
    return (
      <App
        remote={runtime}
        remoteOnline={online}
        onRemoteLogout={() => void logout()}
      />
    );
  }

  const protectedShare = shareMode === "protected";
  return (
    <main className="logic-root remoteLogin">
      <WorkbenchWindowBar badge={`REMOTE · ${hostLabel}`} />
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (busy) return;
          if (editingUrl) {
            setEditingUrl(false);
            setShareMode(null);
            setTargetUrl(urlDraft.trim() || targetUrl);
            setAttempt((current) => current + 1);
            return;
          }
          if (protectedShare) void login();
          else reconnect();
        }}
      >
        <Globe size={32} aria-hidden="true" />
        <h1>{t(protectedShare ? "loginTitle" : "title")}</h1>
        <p className="remoteWindowTarget">{hostLabel}</p>
        {editingUrl ? (
          <label>
            {t("clientUrlLabel")}
            <input
              name="remote-url"
              required
              value={urlDraft}
              onChange={(event) => setUrlDraft(event.target.value)}
            />
          </label>
        ) : (
          protectedShare && (
            <>
              <p>{t("loginHint")}</p>
              <label>
                {t("clientNameLabel")}
                <input
                  name="browser-name"
                  required
                  maxLength={80}
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                />
              </label>
              <label>
                {t("code")}
                <input
                  name="access-code"
                  type="password"
                  autoComplete="off"
                  required
                  maxLength={128}
                  value={code}
                  onChange={(event) => setCode(event.target.value)}
                />
              </label>
            </>
          )
        )}
        <button className="remotePrimary" disabled={busy}>
          {t(busy ? "working" : editingUrl || protectedShare ? "login" : "reconnect")}
        </button>
        {error && (
          <p className="remoteError" role="alert">
            {error}
          </p>
        )}
        <div className="remoteLoginFooterActions">
          <button
            type="button"
            className="remoteLanguage"
            onClick={() => {
              setEditingUrl((prev) => !prev);
              setUrlDraft(targetUrl);
            }}
          >
            {t("clientSwitchUrl")}
          </button>
          <button
            type="button"
            className="remoteLanguage"
            onClick={() => void i18n.changeLanguage(i18n.language === "zh-CN" ? "en" : "zh-CN")}
          >
            中文 / English
          </button>
        </div>
      </form>
    </main>
  );
}
