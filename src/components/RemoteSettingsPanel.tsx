import { Copy, Globe, Check, PlugZap, Server } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { isTauriRuntime } from "../lib/api";
import {
  configureRemote,
  readRemoteSetup,
  revokeRemoteClient,
  transferRemoteSessionControl,
  type RemoteSettings,
  type RemoteSetup,
} from "../lib/remote";
import type { RemoteRuntime } from "../lib/remoteRuntime";
import { RemoteConnectForm, type ConnectedDesktopRemoteSummary } from "./RemoteConnectForm";

export interface RemoteSettingsPanelProps {
  initialTab?: "host" | "connect";
  connectedHosts?: ConnectedDesktopRemoteSummary[];
  onConnectedInWindow?: (runtime: RemoteRuntime) => void;
  onDisconnectHost?: (hostId: string) => void;
}

export function RemoteSettingsPanel({
  initialTab = "host",
  connectedHosts = [],
  onConnectedInWindow,
  onDisconnectHost,
}: RemoteSettingsPanelProps = {}) {
  const { t } = useTranslation("remote");
  const [modeTab, setModeTab] = useState<"host" | "connect">(initialTab);
  const [setup, setSetup] = useState<RemoteSetup | null>(null);
  const [draft, setDraft] = useState<RemoteSettings | null>(null);
  const [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    [copied, setCopied] = useState("");
  const desktop = isTauriRuntime();

  useEffect(() => {
    setModeTab(initialTab);
  }, [initialTab]);
  const activeSettings = setup?.status.enabled ? setup.status.settings : draft;
  const activePublicShare = activeSettings?.share_mode === "public_view";
  const connectHint = activePublicShare
    ? (activeSettings.can_capture ? "publicCaptureConnectHint" : activeSettings.can_edit ? "publicEditConnectHint" : "publicConnectHint")
    : "connectHint";
  const accessCode = setup?.status.access_code;
  useEffect(() => {
    if (!desktop) return;
    let active = true;
    const refresh = async () => {
      try {
        const v = await readRemoteSetup();
        if (active) {
          setSetup(v);
          setDraft((old) => old ?? v.status.settings);
        }
      } catch (e) {
        if (active) setError(String(e));
      }
    };
    void refresh();
    const timer = setInterval(() => void refresh(), 3000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [desktop]);
  const replaceUrlPort = (raw: string, port: number) => {
    try {
      const parsed = new URL(raw);
      parsed.port = String(port);
      return parsed.origin;
    } catch {
      return raw;
    }
  };
  const change = (patch: Partial<RemoteSettings>) =>
    setDraft((old) => (old ? { ...old, ...patch } : old));
  async function apply(enabled: boolean) {
    if (!draft) return;
    setBusy(true);
    setError("");
    setCopied("");
    try {
      const normalized: RemoteSettings = {
        ...draft,
        extra_public_urls: (draft.extra_public_urls ?? [])
          .map((item) => item.trim())
          .filter(Boolean),
      };
      const status = await configureRemote(enabled, normalized);
      setDraft(status.settings);
      setSetup(await readRemoteSetup());
    } catch (e) {
      setError(String(e));
      try {
        setSetup(await readRemoteSetup());
      } catch {
        /* Retain error */
      }
    } finally {
      setBusy(false);
    }
  }
  async function copy(value: string, kind: string) {
    try {
      await writeText(value);
      setCopied(kind);
    } catch (e) {
      setError(String(e));
    }
  }
  async function revoke(id: string) {
    setBusy(true);
    try {
      await revokeRemoteClient(id);
      setSetup(await readRemoteSetup());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  async function transferControl(sessionId: string, targetClientId: string | null) {
    setBusy(true);
    setError("");
    try {
      await transferRemoteSessionControl(sessionId, targetClientId);
      setSetup(await readRemoteSetup());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="mcpPanel remoteSettings">
      <header className="mcpIntro">
        <Globe size={21} />
        <div>
          <h3>{t("title")}</h3>
          <p>{modeTab === "connect" ? t("clientConnectDescription") : t("description")}</p>
        </div>
      </header>
      {desktop && (
        <div className="remotePanelTabs" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={modeTab === "host"}
            className={`remotePanelTab ${modeTab === "host" ? "active" : ""}`}
            onClick={() => setModeTab("host")}
          >
            <Server size={13} />
            <span>{t("tabHost")}</span>
            {setup?.status.enabled && <span className="remoteStatusDot online" />}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={modeTab === "connect"}
            className={`remotePanelTab ${modeTab === "connect" ? "active" : ""}`}
            onClick={() => setModeTab("connect")}
          >
            <PlugZap size={13} />
            <span>{t("tabConnect")}</span>
            {connectedHosts.length > 0 && (
              <span className="remotePanelTabBadge">{connectedHosts.length}</span>
            )}
          </button>
        </div>
      )}
      {!desktop && <p className="mcpNotice">{t("desktopRequired")}</p>}
      {desktop && modeTab === "connect" && (
        <section className="mcpSetupCard">
          <RemoteConnectForm
            primaryMode="new-window"
            connectedHosts={connectedHosts}
            onConnectedInWindow={onConnectedInWindow}
            onDisconnectHost={onDisconnectHost}
            compact
          />
        </section>
      )}
      {modeTab === "host" && draft && (
        <>
          <section className="mcpSetupCard">
            <h4 className="mcpStepHeading">
              <span>1</span>
              {t("network")}
            </h4>
            <label className="mcpPermission">
              <input
                type="checkbox"
                checked={draft.listen_on_lan}
                disabled={busy}
                onChange={(e) => {
                  const checked = e.target.checked;
                  const detected = (setup?.suggested_lan_urls ?? (setup?.suggested_lan_url ? [setup.suggested_lan_url] : []))
                    .map((url) => replaceUrlPort(url, draft.port));
                  change({
                    listen_on_lan: checked,
                    public_url: checked
                      ? (detected[0] ?? draft.public_url)
                      : `http://127.0.0.1:${draft.port}`,
                    extra_public_urls: checked ? detected.slice(1) : [],
                  });
                }}
              />
              <span>
                {t("lan")}
                <small>{t("lanHint")}</small>
              </span>
            </label>
            <label className="mcpFieldLabel">
              {t("url")}
              <input
                className="remoteSettingInput"
                value={draft.public_url}
                disabled={busy}
                onChange={(e) => change({ public_url: e.target.value })}
              />
            </label>
            <p className="mcpHint">{t("urlHint")}</p>
            {draft.listen_on_lan && (
              <>
                <label className="mcpFieldLabel">
                  {t("extraUrls")}
                  <textarea
                    className="remoteSettingInput"
                    rows={2}
                    value={(draft.extra_public_urls ?? []).join("\n")}
                    disabled={busy}
                    onChange={(e) =>
                      change({
                        extra_public_urls: e.target.value.split(/\r?\n/),
                      })
                    }
                  />
                </label>
                <p className="mcpHint">{t("extraUrlsHint")}</p>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    const detected = (setup?.suggested_lan_urls ?? (setup?.suggested_lan_url ? [setup.suggested_lan_url] : []))
                      .map((url) => replaceUrlPort(url, draft.port));
                    if (detected.length) {
                      change({
                        public_url: detected[0],
                        extra_public_urls: detected.slice(1),
                      });
                    }
                  }}
                >
                  {t("detectLanUrls")}
                </button>
              </>
            )}
            <label className="mcpPort">
              {t("port")}
              <input
                type="number"
                min={1024}
                max={65535}
                value={draft.port}
                disabled={busy}
                onChange={(e) => {
                  const port = Number(e.target.value);
                  change({
                    port,
                    public_url: replaceUrlPort(draft.public_url, port),
                    extra_public_urls: (draft.extra_public_urls ?? []).map((item) =>
                      item.trim() ? replaceUrlPort(item.trim(), port) : item,
                    ),
                  });
                }}
              />
            </label>
          </section>
          <section className="mcpSetupCard">
            <h4 className="mcpStepHeading">
              <span>2</span>
              {t("permissions")}
            </h4>
            <label className="mcpPermission">
              <input
                type="radio"
                name="remote-share-mode"
                value="protected"
                checked={draft.share_mode === "protected"}
                disabled={busy}
                onChange={() => change({ share_mode: "protected" })}
              />
              <span>
                {t("protectedShare")}
                <small>{t("protectedShareHint")}</small>
              </span>
            </label>
            <label className="mcpPermission">
              <input
                type="radio"
                name="remote-share-mode"
                value="public_view"
                checked={draft.share_mode === "public_view"}
                disabled={busy}
                onChange={() => change({ share_mode: "public_view", can_edit: false, can_capture: false })}
              />
              <span>
                {t("publicShare")}
                <small>{t("publicShareHint")}</small>
              </span>
            </label>
            <label className="mcpPermission">
              <input
                type="checkbox"
                checked={draft.can_edit}
                disabled={busy}
                onChange={(e) => change({ can_edit: e.target.checked })}
              />
              <span>
                {t("allowEdit")}
                <small>{t(draft.share_mode === "public_view" ? "publicEditHint" : "sharedHint")}</small>
              </span>
            </label>
            <label className="mcpPermission">
              <input
                type="checkbox"
                checked={draft.can_capture}
                disabled={busy}
                onChange={(event) => change({ can_capture: event.target.checked })}
              />
              <span>
                {t("allowCapture")}
                <small>{t(draft.share_mode === "public_view" ? "publicCaptureHint" : "captureHint")}</small>
              </span>
            </label>
            <div className="mcpServiceRow">
              <div
                className={`mcpServiceStatus ${setup?.status.enabled ? "enabled" : ""}`}
              >
                <i />
                {t(setup?.status.enabled ? "enabled" : "disabled")}
              </div>
              <button
                className="mcpPrimary"
                disabled={
                  busy ||
                  !Number.isInteger(draft.port) ||
                  draft.port < 1024 ||
                  draft.port > 65535
                }
                onClick={() => void apply(true)}
              >
                {t(setup?.status.enabled ? "apply" : "enable")}
              </button>
              {setup?.status.enabled && (
                <button disabled={busy} onClick={() => void apply(false)}>
                  {t("disable")}
                </button>
              )}
            </div>
            <p className="mcpHint">{t("restartHint")}</p>
          </section>
          <section className="mcpSetupCard">
            <h4 className="mcpStepHeading">
              <span>3</span>
              {t("connect")}
            </h4>
            <p className="mcpHint">{t(connectHint)}</p>
            {setup?.status.enabled && (
              <>
                {[
                  setup.status.settings.public_url,
                  ...(setup.status.settings.extra_public_urls ?? []),
                ]
                  .filter((url, index, list) => Boolean(url) && list.indexOf(url) === index)
                  .map((endpoint, index) => {
                    const copyKey = `url-${index}`;
                    return (
                      <div className="mcpEndpoint" key={endpoint}>
                        <code>{endpoint}</code>
                        <button
                          onClick={() => void copy(endpoint, copyKey)}
                          aria-label={t("copyUrl")}
                        >
                          {copied === copyKey ? (
                            <Check size={13} />
                          ) : (
                            <Copy size={13} />
                          )}
                        </button>
                      </div>
                    );
                  })}
                {accessCode && (
                  <>
                    <label className="mcpFieldLabel">{t("code")}</label>
                    <textarea
                      className="mcpConfig"
                      rows={3}
                      readOnly
                      value={accessCode}
                      onFocus={(e) => e.target.select()}
                    />
                    <button onClick={() => void copy(accessCode, "code")}>
                      <Copy size={13} />
                      {t(copied === "code" ? "copied" : "copyCode")}
                    </button>
                  </>
                )}
              </>
            )}
            <p className="mcpHint">{t(activePublicShare ? "publicAuthorizationHint" : "authorizationHint")}</p>
          </section>
          <section className="mcpSetupCard">
            <h4>
              {t(activePublicShare ? "publicClients" : "clients")}
              {setup?.status.clients.length ? ` (${setup.status.clients.length})` : ""}
            </h4>
            {!setup?.status.clients.length && (
              <p className="mcpHint">{t(activePublicShare ? "noPublicClients" : "noClients")}</p>
            )}
            {setup?.status.clients.map((client) => (
              <div className="mcpAuthorizedClient" key={client.id}>
                <span>
                  <span className={`remotePresenceDot ${client.online === false ? "offline" : "online"}`} />
                  {client.name}
                  {client.online === false && <small className="remoteClientMeta"> · {t("collabOfflineBadge")}</small>}
                </span>
                <button disabled={busy} onClick={() => void revoke(client.id)}>
                  {t("revoke")}
                </button>
              </div>
            ))}
            {Boolean(setup?.status.session_controls?.length) && (
              <>
                <h5 className="remoteSubHeading">{t("collabSessionControlTitle")}</h5>
                {setup?.status.session_controls?.map((entry) => (
                  <div className="mcpAuthorizedClient remoteControlRow" key={entry.session_id}>
                    <span className="remoteControlSessionId" title={entry.session_id}>
                      <code>{entry.session_id}</code>
                      <small className="remoteClientMeta">
                        {entry.controller_name ?? t("collabUnassigned")}
                      </small>
                    </span>
                    <div className="remoteControlActions">
                      <select
                        aria-label={entry.session_id}
                        disabled={busy}
                        value={entry.controller_id ?? ""}
                        onChange={(e) =>
                          void transferControl(entry.session_id, e.target.value ? e.target.value : null)
                        }
                      >
                        <option value="">{t("collabUnassigned")}</option>
                        {setup.status.clients.map((client) => (
                          <option key={client.id} value={client.id}>
                            {client.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>
                ))}
              </>
            )}
          </section>
        </>
      )}
      {error && (
        <p className="mcpError" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
