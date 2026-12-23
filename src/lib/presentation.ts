import { invoke } from "@tauri-apps/api/core";
import type { UiSession } from "../App";
import type { UiAnalogChannelSettings } from "./analogChannels";
import { currentRemoteRuntime } from "./remoteRuntime";
import { sameCapture, type CaptureRef, type WorkbenchSnapshot } from "./workbench";

interface PresentationLayout {
  labels: string[];
  order: number[];
  heights: number[];
  hidden: boolean[];
  manual: boolean;
  analog_channels: UiAnalogChannelSettings[];
  analog_sample_rate_hz: number;
}

export interface CapturePresentation {
  name: string;
  notes: string;
  layout: PresentationLayout;
}

export interface PresentationStatus {
  revision: string;
  value: CapturePresentation;
}

export function capturePresentation(session: UiSession): CapturePresentation {
  return {
    name: session.name,
    notes: session.notes,
    layout: {
      labels: session.channelLabels,
      order: session.channelOrder,
      heights: session.channelHeights,
      hidden: session.hiddenDigitalChannels,
      manual: session.manualChannelLayout,
      analog_channels: session.deviceSettings.analogChannels,
      analog_sample_rate_hz: session.deviceSettings.analogSampleRateHz,
    },
  };
}

function layoutKey(layout: PresentationLayout) {
  return JSON.stringify([
    layout.labels, layout.order, layout.heights, layout.hidden, layout.manual, layout.analog_sample_rate_hz,
    layout.analog_channels.map(({ enabled, height, label, offsetVolts, rangeVolts, unit, viewOffsetVolts, viewRangeVolts }) =>
      [enabled, height, label, offsetVolts, rangeVolts, unit, viewOffsetVolts, viewRangeVolts]),
  ]);
}

export function presentationKey(value: CapturePresentation) {
  return JSON.stringify([value.name, value.notes, layoutKey(value.layout)]);
}

export function applyCapturePresentation(
  session: UiSession,
  capture: CaptureRef,
  status: PresentationStatus,
  submitted?: CapturePresentation,
  force = false,
): UiSession {
  const snapshot = session.workbenchSnapshot;
  const previous = snapshot && sameCapture(snapshot.context, capture) ? snapshot.presentation : undefined;
  if (!force) {
    if (previous && BigInt(previous.revision) > BigInt(status.revision)) return session;
    if (previous?.revision === status.revision && !submitted) return session;
  }

  const base = force ? undefined : (submitted ?? previous?.value);
  const draft = capturePresentation(session);
  const incoming = status.value;
  const layout = base && layoutKey(draft.layout) !== layoutKey(base.layout) ? draft.layout : incoming.layout;
  return {
    ...session,
    name: base && draft.name !== base.name ? draft.name : incoming.name,
    notes: base && draft.notes !== base.notes ? draft.notes : incoming.notes,
    channelLabels: layout.labels,
    channelOrder: layout.order,
    channelHeights: layout.heights,
    hiddenDigitalChannels: layout.hidden,
    manualChannelLayout: layout.manual,
    deviceSettings: {
      ...session.deviceSettings,
      analogChannels: layout.analog_channels,
      analogSampleRateHz: layout.analog_sample_rate_hz,
    },
  };
}

export function writeCapturePresentation(snapshot: WorkbenchSnapshot, value: CapturePresentation): Promise<PresentationStatus> {
  const { session_id, capture_id, data_revision } = snapshot.context;
  const request = { capture: { session_id, capture_id, data_revision }, expected_revision: snapshot.presentation?.revision ?? "0", value };
  const remote = currentRemoteRuntime();
  return remote
    ? remote.request(`/sessions/${encodeURIComponent(session_id)}/presentation`, request)
    : invoke("workbench_set_presentation", { request });
}
