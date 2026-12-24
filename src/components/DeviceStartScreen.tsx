import type { TFunction } from "i18next";
import { Download, Globe, RefreshCw, Unplug, Usb } from "lucide-react";
import { useTranslation } from "react-i18next";
import devicePattern from "../assets/start-screen/device-pattern.png";
import remoteNetworkPattern from "../assets/start-screen/remote-network-pattern.svg";
import { DeviceInfo } from "../lib/api";
import type { RemoteRuntime } from "../lib/remoteRuntime";
import { RemoteConnectForm, type ConnectedDesktopRemoteSummary } from "./RemoteConnectForm";
import { UsbSpeedIcon, usbSpeedFromLinkSpeed, usbSpeedLabel } from "./UsbSpeedIcon";

export interface DesktopRemoteStartOptions {
  connectedHosts: Array<ConnectedDesktopRemoteSummary & { devices: DeviceInfo[] }>;
  onConnectedInWindow: (runtime: RemoteRuntime) => void;
  onDisconnectHost: (hostId: string) => void;
}

interface DeviceStartScreenProps {
  busy: boolean;
  devices: DeviceInfo[];
  selectedDevice: string;
  onOpenCapture: () => void;
  onRefreshDevices: () => void;
  onCreateSessionWithDevice: (deviceId: string) => void;
  onSelectDevice: (deviceId: string) => void;
  onRequestDevice?: () => void | Promise<void>;
  showCaptureImport?: boolean;
  desktopRemoteClient?: DesktopRemoteStartOptions;
}

export function DeviceStartScreen({
  busy,
  devices,
  selectedDevice,
  onOpenCapture,
  onRefreshDevices,
  onCreateSessionWithDevice,
  onSelectDevice,
  onRequestDevice,
  showCaptureImport = true,
  desktopRemoteClient,
}: DeviceStartScreenProps) {
  const { t } = useTranslation(["start", "remote"]);
  const physicalDevices = devices.filter((device) => device.kind === "Usb");
  const demoDevices = devices.filter((device) => device.kind === "Fake");
  const selectedDemo = demoDevices.find((device) => device.id === selectedDevice) ?? demoDevices[0];

  return (
    <div className="sessionPlaceholder">
      <div className={`devicePrompts ${desktopRemoteClient ? "dual" : "single"}`}>
        <DevicePromptCard imageSrc={devicePattern}>
          {desktopRemoteClient && (
            <div className="devicePromptHeader">
              <Usb size={15} />
              <span>{t("start:localDevicesHeading")}</span>
            </div>
          )}
          <DeviceList
            busy={busy}
            devices={physicalDevices}
            emptyLabel={t("start:noDeviceDetected")}
            onRefreshDevices={onRefreshDevices}
            onCreateSessionWithDevice={onCreateSessionWithDevice}
            onSelectDevice={onSelectDevice}
            onRequestDevice={onRequestDevice}
            selectedDevice={selectedDevice}
          />
          {selectedDemo && (
            <button
              className="saleaeSecondaryButton demoDeviceButton"
              disabled={busy}
              onClick={() => {
                onSelectDevice(selectedDemo.id);
                onCreateSessionWithDevice(selectedDemo.id);
              }}
              type="button"
            >
              {t("start:tryDemoDevice")}
            </button>
          )}
        </DevicePromptCard>

        {desktopRemoteClient && (
          <section className="devicePrompt remoteStartPrompt">
            <img alt="" src={remoteNetworkPattern} />
            <div className="devicePromptContent remoteStartContent">
              <div className="devicePromptHeader">
                <Globe size={15} />
                <span>{t("start:connectRemoteHost")}</span>
                {desktopRemoteClient.connectedHosts.length > 0 && (
                  <span className="remoteStartConnectedPill">
                    <span className="remoteStatusDot online" />
                    {desktopRemoteClient.connectedHosts.length}
                  </span>
                )}
              </div>

              {desktopRemoteClient.connectedHosts.length > 0 && (
                <div className="remoteStartDeviceGroups">
                  {desktopRemoteClient.connectedHosts.map((host) => (
                    <div key={host.hostId} className="remoteStartDeviceGroup">
                      <div className="remoteStartHostBar">
                        <div className="remoteStartHostTitle" title={host.origin}>
                          <span className={`remoteStatusDot ${host.online ? "online" : "offline"}`} />
                          <span>{host.hostLabel}</span>
                        </div>
                        <button
                          type="button"
                          className="remoteStartDisconnectButton"
                          title={t("remote:clientDisconnect")}
                          aria-label={t("remote:clientDisconnect")}
                          onClick={() => desktopRemoteClient.onDisconnectHost(host.hostId)}
                        >
                          <Unplug size={12} />
                        </button>
                      </div>
                      {host.devices.length > 0 && (
                        <div className="realDeviceList">
                          {host.devices.map((device) => (
                            <button
                              className={`realDeviceOption ${device.id === selectedDevice ? "selected" : ""}`}
                              disabled={busy || !host.online}
                              key={device.id}
                              onClick={() => {
                                onSelectDevice(device.id);
                                onCreateSessionWithDevice(device.id);
                              }}
                              title={`${host.hostLabel} · ${device.label}`}
                              type="button"
                            >
                              <Globe size={14} />
                              <span className="realDeviceName">{device.label}</span>
                              <span className={`realDeviceStatus ${device.ready ? "ready" : ""}`}>
                                {device.ready ? t("start:deviceReady") : t("start:deviceFound")}
                              </span>
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  ))}
                </div>
              )}

              <RemoteConnectForm
                primaryMode="current-window"
                variant="start-card"
                connectedHosts={desktopRemoteClient.connectedHosts}
                onConnectedInWindow={desktopRemoteClient.onConnectedInWindow}
                onDisconnectHost={desktopRemoteClient.onDisconnectHost}
              />
            </div>
          </section>
        )}
      </div>

      {showCaptureImport && <div className="loadCaptureFile">
        <div className="loadCaptureTitle">{t("start:loadCaptureFile")}</div>
        <div className="fileChooser">
          <div className="dragDrop">
            <Download size={16} />
            {t("start:dragDropHere")}
          </div>
          <button className="saleaePrimaryButton" onClick={onOpenCapture} type="button">
            {t("start:chooseFile")}
          </button>
        </div>
      </div>}
    </div>
  );
}

interface DevicePromptCardProps {
  children: React.ReactNode;
  imageSrc: string;
}

function DevicePromptCard({ children, imageSrc }: DevicePromptCardProps) {
  return (
    <section className="devicePrompt">
      <img alt="" src={imageSrc} />
      <div className="devicePromptContent">{children}</div>
    </section>
  );
}

interface DeviceListProps {
  busy: boolean;
  devices: DeviceInfo[];
  emptyLabel: string;
  selectedDevice: string;
  onRefreshDevices: () => void;
  onCreateSessionWithDevice: (deviceId: string) => void;
  onSelectDevice: (deviceId: string) => void;
  onRequestDevice?: () => void | Promise<void>;
}

/**
 * Bus, address and serial number are how you tell two identical instruments
 * apart, but they made every row unreadable when they were part of the label.
 * Keep them reachable on hover instead.
 */
function deviceLocation(device: DeviceInfo, t: TFunction): string {
  const parts = [device.label];
  if (device.bus != null && device.address != null) {
    parts.push(t("usbBusAddress", { address: device.address, bus: device.bus }));
  }
  if (device.serial_number) {
    parts.push(t("serialNumber", { serial: device.serial_number }));
  }
  return parts.join(" · ");
}

function DeviceList({
  busy,
  devices,
  emptyLabel,
  selectedDevice,
  onRefreshDevices,
  onCreateSessionWithDevice,
  onSelectDevice,
  onRequestDevice,
}: DeviceListProps) {
  const { t } = useTranslation("start");

  if (devices.length === 0) {
    return (
      <div className="devicePromptEmpty">
        <span>{emptyLabel}</span>
        <button className="saleaeSecondaryButton compact" disabled={busy} onClick={onRefreshDevices} type="button">
          <RefreshCw size={14} />
          {t("refresh")}
        </button>
        {onRequestDevice && (
          <button className="saleaePrimaryButton" disabled={busy} onClick={() => void onRequestDevice()} type="button">
            <Usb size={14} />
            {t("connectWebUsb")}
          </button>
        )}
      </div>
    );
  }

  return (
    <div className="realDeviceList">
      {devices.map((device) => {
        const isSelected = device.id === selectedDevice;
        const usbSpeed = usbSpeedFromLinkSpeed(device.usb_speed);
        return (
          <button
            className={`realDeviceOption ${isSelected ? "selected" : ""}`}
            disabled={busy}
            key={device.id}
            onClick={() => {
              onSelectDevice(device.id);
              onCreateSessionWithDevice(device.id);
            }}
            title={deviceLocation(device, t)}
            type="button"
          >
            <UsbSpeedIcon speed={usbSpeed} title={usbSpeedLabel(usbSpeed)} />
            <span>{device.label}</span>
            <small>{device.ready ? t("deviceReady") : t("deviceFound")}</small>
          </button>
        );
      })}
      {onRequestDevice && (
        <button className="saleaePrimaryButton" disabled={busy} onClick={() => void onRequestDevice()} type="button">
          <Usb size={14} />
          {t("connectWebUsb")}
        </button>
      )}
    </div>
  );
}
