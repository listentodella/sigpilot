import { Globe } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import App from "../App";
import {
  readSavedRemoteDisplayName,
  remoteJson,
  RemoteError,
  saveRemoteDisplayName,
  type RemoteConnection,
  type RemoteConnectionProbe,
  type RemoteShareMode,
} from "../lib/remote";
import { RemoteRuntime } from "../lib/remoteRuntime";
import { WorkbenchWindowBar } from "./WorkbenchChrome";

export function RemoteLogin() {
  const { t, i18n } = useTranslation("remote");
  const [runtime, setRuntime] = useState<RemoteRuntime | null>(null);
  const [shareMode, setShareMode] = useState<RemoteShareMode | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [code, setCode] = useState("");
  const [name, setName] = useState(() => readSavedRemoteDisplayName() || "Browser");
  const [busy, setBusy] = useState(true);
  const [online, setOnline] = useState(true);
  const [error, setError] = useState("");

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    async function connect() {
      try {
        const existing = await remoteJson<RemoteConnectionProbe>("/connection", undefined, signal);
        if (signal.aborted) return;
        setShareMode(existing.share_mode);
        const savedName = readSavedRemoteDisplayName();
        const connection = existing.client === null
          ? await remoteJson<RemoteConnection>(
              "/connection",
              savedName ? { name: savedName } : {},
              signal,
            )
          : existing;
        if (!signal.aborted) {
          setOnline(true);
          setRuntime(new RemoteRuntime(connection));
        }
      } catch (error) {
        if (signal.aborted) return;
        if (error instanceof RemoteError && error.status === 401) setShareMode("protected");
        else setError(error instanceof RemoteError && error.status === 409 ? i18n.t("remote:browserOccupied") : String(error));
      } finally {
        if (!signal.aborted) setBusy(false);
      }
    }
    void connect();
    return () => controller.abort();
  }, [attempt, i18n]);

  useEffect(() => {
    if (!runtime) return;
    void runtime.poll(setOnline, () => {
      setError(t("authorizationEnded"));
      setRuntime(null);
    });
    return () => runtime.dispose();
  }, [runtime]);

  async function login() {
    setBusy(true);
    setError("");
    try {
      const trimmedName = name.trim();
      const connection = await remoteJson<RemoteConnection>("/login", { code: code.trim(), name: trimmedName });
      if (trimmedName) saveRemoteDisplayName(trimmedName);
      setOnline(true);
      setCode("");
      setRuntime(new RemoteRuntime(connection));
    } catch (error) {
      setError(error instanceof RemoteError && error.status === 409 ? t("browserOccupied") : String(error));
    } finally {
      setBusy(false);
    }
  }

  async function logout() {
    try {
      await runtime?.request("/logout", {});
      setError("");
      setRuntime(null);
    } catch (error) {
      if (error instanceof RemoteError && error.status === 401) setRuntime(null);
      else setOnline(false);
    }
  }

  function reconnect() {
    setBusy(true);
    setError("");
    setAttempt((current) => current + 1);
  }

  if (runtime) return <App remote={runtime} remoteOnline={online} onRemoteLogout={() => void logout()} />;

  const protectedShare = shareMode === "protected";
  return (
    <main className="logic-root remoteLogin">
      <WorkbenchWindowBar badge="WEB" />
      <form onSubmit={(event) => {
        event.preventDefault();
        if (busy) return;
        if (protectedShare) void login(); else reconnect();
      }}>
        <Globe size={32} aria-hidden="true" />
        <h1>{t(protectedShare ? "loginTitle" : "title")}</h1>
        {protectedShare && (
          <>
            <p>{t("loginHint")}</p>
            <label>{t("browserName")}
              <input name="browser-name" required maxLength={80} value={name} onChange={(event) => setName(event.target.value)} />
            </label>
            <label>{t("code")}
              <input name="access-code" type="password" autoComplete="off" required maxLength={128} value={code} onChange={(event) => setCode(event.target.value)} />
            </label>
          </>
        )}
        <button className="remotePrimary" disabled={busy}>{t(busy ? "working" : protectedShare ? "login" : "reconnect")}</button>
        {error && <p className="remoteError" role="alert">{error}</p>}
        <button type="button" className="remoteLanguage" onClick={() => void i18n.changeLanguage(i18n.language === "zh-CN" ? "en" : "zh-CN")}>
          中文 / English
        </button>
      </form>
    </main>
  );
}
