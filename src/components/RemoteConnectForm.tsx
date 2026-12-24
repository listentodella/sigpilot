import { ExternalLink, Globe, Link2, PlugZap, Unplug, X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  closeDesktopRemoteHost,
  createDesktopRemoteTransport,
  openDesktopRemoteHost,
  openDesktopRemoteWindow,
  readRecentRemoteHosts,
  readSavedRemoteDisplayName,
  RemoteError,
  remoteJsonWithTransport,
  removeRecentRemoteHost,
  saveRecentRemoteHost,
  saveRemoteDisplayName,
  type RecentRemoteHost,
  type RemoteConnection,
  type RemoteConnectionProbe,
} from "../lib/remote";
import { RemoteRuntime } from "../lib/remoteRuntime";

export interface ConnectedDesktopRemoteSummary {
  hostId: string;
  origin: string;
  hostLabel: string;
  online: boolean;
  deviceCount: number;
  sessionCount: number;
}

export interface RemoteConnectFormProps {
  primaryMode: "current-window" | "new-window";
  connectedHosts?: ConnectedDesktopRemoteSummary[];
  onConnectedInWindow?: (runtime: RemoteRuntime) => void;
  onDisconnectHost?: (hostId: string) => void;
  compact?: boolean;
  variant?: "panel" | "start-card";
}

export function RemoteConnectForm({
  primaryMode,
  connectedHosts = [],
  onConnectedInWindow,
  onDisconnectHost,
  compact = false,
  variant = "panel",
}: RemoteConnectFormProps) {
  const isStartCard = variant === "start-card";
  const { t } = useTranslation("remote");
  const [recentHosts, setRecentHosts] = useState<RecentRemoteHost[]>(() => readRecentRemoteHosts());
  const [url, setUrl] = useState(() => readRecentRemoteHosts()[0]?.origin ?? "");
  const [name, setName] = useState(() => readSavedRemoteDisplayName() || "SigPilot Desktop");
  const [code, setCode] = useState("");
  const [needsCode, setNeedsCode] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function connectInCurrentWindow(targetUrl = url) {
    const trimmedUrl = targetUrl.trim();
    if (!trimmedUrl || busy) return;
    setBusy(true);
    setError("");
    let openedHostId: string | null = null;
    try {
      const opened = await openDesktopRemoteHost(trimmedUrl);
      openedHostId = opened.host_id;
      if (connectedHosts.some((host) => host.origin === opened.origin)) {
        await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
        openedHostId = null;
        setError(t("clientAlreadyConnected"));
        return;
      }
      const transport = createDesktopRemoteTransport(opened.host_id);
      const trimmedName = name.trim() || "SigPilot Desktop";
      let connection: RemoteConnection;

      if (needsCode && code.trim()) {
        connection = await remoteJsonWithTransport<RemoteConnection>(transport, "/login", {
          code: code.trim(),
          name: trimmedName,
        });
        saveRemoteDisplayName(trimmedName);
      } else {
        try {
          const probe = await remoteJsonWithTransport<RemoteConnectionProbe>(transport, "/connection");
          connection =
            probe.client === null
              ? await remoteJsonWithTransport<RemoteConnection>(transport, "/connection", { name: trimmedName })
              : probe;
          saveRemoteDisplayName(trimmedName);
        } catch (probeErr) {
          if (probeErr instanceof RemoteError && probeErr.status === 401) {
            await closeDesktopRemoteHost(opened.host_id).catch(() => undefined);
            openedHostId = null;
            setUrl(opened.origin);
            setNeedsCode(true);
            return;
          }
          throw probeErr;
        }
      }

      setRecentHosts(saveRecentRemoteHost(opened.origin, opened.host_label));
      const runtime = new RemoteRuntime(connection, {
        hostId: opened.host_id,
        origin: opened.origin,
        hostLabel: opened.host_label,
        transport,
        namespaced: true,
      });
      openedHostId = null;
      setCode("");
      setNeedsCode(false);
      onConnectedInWindow?.(runtime);
    } catch (err) {
      if (openedHostId) {
        await closeDesktopRemoteHost(openedHostId).catch(() => undefined);
      }
      if (err instanceof RemoteError && err.status === 409) {
        setError(t("browserOccupied"));
      } else {
        setError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setBusy(false);
    }
  }

  async function openInNewWindow(targetUrl = url) {
    const trimmedUrl = targetUrl.trim();
    if (!trimmedUrl || busy) return;
    setBusy(true);
    setError("");
    try {
      await openDesktopRemoteWindow(trimmedUrl);
      const normalized = trimmedUrl.includes("://") ? trimmedUrl : `http://${trimmedUrl}`;
      setRecentHosts(saveRecentRemoteHost(normalized.replace(/\/+$/, "")));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  function handleSubmit(event: React.FormEvent) {
    event.preventDefault();
    if (primaryMode === "new-window" && !needsCode) {
      void openInNewWindow();
    } else {
      void connectInCurrentWindow();
    }
  }

  const canSubmit = Boolean(url.trim()) && !busy;

  return (
    <div className={`remoteConnectForm ${compact ? "compact" : ""} ${isStartCard ? "startCard" : ""}`}>
      <form onSubmit={handleSubmit} className="remoteConnectFields">
        {isStartCard ? (
          <div className="remoteStartUrlField">
            <Link2 size={14} className="remoteStartUrlIcon" aria-hidden="true" />
            <input
              className="remoteStartUrlInput"
              type="text"
              aria-label={t("clientUrlLabel")}
              value={url}
              disabled={busy}
              placeholder={t("clientUrlPlaceholder")}
              onChange={(event) => {
                setUrl(event.target.value);
                setNeedsCode(false);
                setError("");
              }}
            />
          </div>
        ) : (
          <label className="remoteConnectLabel">
            <span>{t("clientUrlLabel")}</span>
            <input
              className="remoteSettingInput"
              type="text"
              value={url}
              disabled={busy}
              placeholder={t("clientUrlPlaceholder")}
              onChange={(event) => {
                setUrl(event.target.value);
                setNeedsCode(false);
                setError("");
              }}
            />
          </label>
        )}

        {needsCode && (
          <div className="remoteConnectAuthBox">
            <p className="remoteConnectAuthHint">{t("clientProtectedPrompt")}</p>
            <div className={isStartCard ? "remoteConnectAuthGrid" : "remoteConnectAuthStack"}>
              <label className="remoteConnectLabel">
                <span>{t("clientNameLabel")}</span>
                <input
                  className="remoteSettingInput"
                  type="text"
                  maxLength={80}
                  value={name}
                  disabled={busy}
                  onChange={(event) => setName(event.target.value)}
                />
              </label>
              <label className="remoteConnectLabel">
                <span>{t("code")}</span>
                <input
                  className="remoteSettingInput"
                  type="password"
                  autoComplete="off"
                  autoFocus
                  maxLength={128}
                  value={code}
                  disabled={busy}
                  onChange={(event) => setCode(event.target.value)}
                />
              </label>
            </div>
          </div>
        )}

        <div className="remoteConnectActions">
          {primaryMode === "new-window" ? (
            <>
              <button
                type="submit"
                className="saleaePrimaryButton"
                disabled={!canSubmit}
              >
                <ExternalLink size={14} />
                {busy ? t("working") : needsCode ? t("login") : t("clientOpenNewWindow")}
              </button>
              {onConnectedInWindow && (
                <button
                  type="button"
                  className="saleaeSecondaryButton"
                  disabled={!canSubmit}
                  onClick={() => void connectInCurrentWindow()}
                >
                  <PlugZap size={14} />
                  {t("clientConnectInWindow")}
                </button>
              )}
            </>
          ) : (
            <>
              <button
                type="submit"
                className="saleaePrimaryButton"
                disabled={!canSubmit}
              >
                <PlugZap size={14} />
                {busy ? t("working") : needsCode ? t("login") : t("clientConnectInWindow")}
              </button>
              <button
                type="button"
                className="saleaeSecondaryButton"
                disabled={!canSubmit}
                title={t("clientWindowHint")}
                onClick={() => void openInNewWindow()}
              >
                <ExternalLink size={14} />
                {t("clientOpenNewWindow")}
              </button>
            </>
          )}
        </div>

        {!isStartCard && (
          <p className="remoteConnectModeHint">
            {primaryMode === "new-window" ? t("clientWindowHint") : t("clientMixedHint")}
          </p>
        )}

        {error && (
          <p className="remoteConnectError" role="alert">
            {error}
          </p>
        )}
      </form>

      {recentHosts.length > 0 && (
        <div className="remoteRecentSection">
          {!isStartCard && <div className="remoteRecentHeader">{t("clientRecentHosts")}</div>}
          <div className="remoteRecentList">
            {recentHosts.slice(0, isStartCard ? 4 : recentHosts.length).map((host) => (
              <div key={host.origin} className="remoteRecentChip">
                <button
                  type="button"
                  className="remoteRecentChipMain"
                  disabled={busy}
                  title={host.origin}
                  onClick={() => {
                    setUrl(host.origin);
                    setNeedsCode(false);
                    setError("");
                  }}
                >
                  <Link2 size={11} />
                  <span>{host.label}</span>
                </button>
                <button
                  type="button"
                  className="remoteRecentChipRemove"
                  aria-label={t("clientRemoveRecent")}
                  title={t("clientRemoveRecent")}
                  onClick={() => setRecentHosts(removeRecentRemoteHost(host.origin))}
                >
                  <X size={11} />
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      {!isStartCard && connectedHosts.length > 0 && (
        <div className="remoteConnectedSection">
          <div className="remoteRecentHeader">{t("clientConnectedHosts")}</div>
          <div className="remoteConnectedList">
            {connectedHosts.map((host) => (
              <div key={host.hostId} className="remoteConnectedRow">
                <div className="remoteConnectedInfo">
                  <span className={`remoteStatusDot ${host.online ? "online" : "offline"}`} />
                  <Globe size={13} />
                  <div className="remoteConnectedText">
                    <strong title={host.origin}>{host.hostLabel}</strong>
                    <small>{t("clientConnectedMeta", { devices: host.deviceCount, sessions: host.sessionCount })}</small>
                  </div>
                </div>
                {onDisconnectHost && (
                  <button
                    type="button"
                    className="saleaeSecondaryButton compact"
                    onClick={() => onDisconnectHost(host.hostId)}
                  >
                    <Unplug size={12} />
                    {t("clientDisconnect")}
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
