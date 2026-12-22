import type { AnalyzerProtocolMarker } from "./api";

export interface ProtocolMarkerPalette {
  start: string;
  stop: string;
  error: string;
  background: string;
}

export interface ProtocolMarkerBadgeSpec {
  label: string;
  width: number;
  tone: "start" | "stop" | "error" | "channel";
}

export const PROTOCOL_MARKER_BADGES: Partial<
  Record<AnalyzerProtocolMarker["kind"], ProtocolMarkerBadgeSpec>
> = {
  i3c_restart: { label: "Sr", width: 17, tone: "start" },
  i3c_ibi_ack: { label: "IBI", width: 21, tone: "start" },
  i3c_ibi_nack: { label: "IBI×", width: 25, tone: "stop" },
  i3c_hot_join: { label: "HJ", width: 17, tone: "channel" },
  i3c_hdr_enter: { label: "HDR", width: 23, tone: "channel" },
  i3c_hdr_restart: { label: "HR", width: 18, tone: "start" },
  i3c_hdr_exit: { label: "HX", width: 18, tone: "stop" },
  i3c_target_reset: { label: "RST", width: 22, tone: "error" },
  i3c_parity_error: { label: "PAR", width: 22, tone: "error" },
  i3c_tbit_0: { label: "T0", width: 17, tone: "channel" },
  i3c_tbit_1: { label: "T1", width: 17, tone: "channel" },
  i3c_tbit_continue: { label: "T:C", width: 20, tone: "start" },
  i3c_tbit_end: { label: "T:E", width: 19, tone: "stop" },
  i3c_tbit_abort: { label: "T:A", width: 20, tone: "stop" },
};

export function protocolMarkerAccentColor(
  kind: AnalyzerProtocolMarker["kind"],
  channelColor: string,
  palette: ProtocolMarkerPalette,
): string {
  const badge = PROTOCOL_MARKER_BADGES[kind];
  if (badge) {
    if (badge.tone === "start") return palette.start;
    if (badge.tone === "stop") return palette.stop;
    if (badge.tone === "error") return palette.error;
    return channelColor;
  }
  if (kind === "start") return palette.start;
  if (kind === "stop") return palette.stop;
  if (kind.startsWith("error_")) return palette.error;
  return channelColor;
}

/** Shared by the capture overlay and marker demo; coordinates are CSS pixels. */
export function drawProtocolMarker(
  context: CanvasRenderingContext2D,
  centerX: number,
  centerY: number,
  kind: AnalyzerProtocolMarker["kind"],
  channelColor: string,
  palette: ProtocolMarkerPalette,
) {
  context.save();
  context.shadowColor = "rgba(0, 0, 0, 0.5)";
  context.shadowBlur = 1;
  const accentColor = protocolMarkerAccentColor(kind, channelColor, palette);
  context.fillStyle = accentColor;
  context.strokeStyle = accentColor;
  context.lineWidth = 1.25;
  const badge = PROTOCOL_MARKER_BADGES[kind];
  if (badge) {
    const height = 13;
    drawRoundedRect(
      context,
      centerX - badge.width / 2,
      centerY - height / 2,
      badge.width,
      height,
      2.5,
    );
    context.fillStyle = palette.background;
    context.fill();
    context.stroke();
    context.fillStyle = accentColor;
    context.font = "600 8px Roboto, system-ui, sans-serif";
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(badge.label, centerX, centerY);
    context.restore();
    return;
  }
  context.beginPath();
  if (kind === "start") {
    context.arc(centerX, centerY, 3.5, 0, Math.PI * 2);
    context.fill();
  } else if (kind === "dot" || kind === "error_dot") {
    context.arc(centerX, centerY, 2, 0, Math.PI * 2);
    context.fill();
  } else if (kind === "stop" || kind === "square" || kind === "error_square") {
    const side = kind === "stop" ? 7 : 5;
    context.rect(centerX - side / 2, centerY - side / 2, side, side);
    context.fill();
  } else if (kind === "up_arrow" || kind === "down_arrow") {
    const rising = kind === "up_arrow";
    context.moveTo(centerX - 4.5, centerY + (rising ? 3 : -3));
    context.lineTo(centerX, centerY + (rising ? -3 : 3));
    context.lineTo(centerX + 4.5, centerY + (rising ? 3 : -3));
    context.closePath();
    context.fill();
  } else if (kind === "one" || kind === "zero") {
    drawRoundedRect(context, centerX - 6.5, centerY - 6.5, 13, 13, 2);
    context.fillStyle = palette.background;
    context.fill();
    context.stroke();
    context.fillStyle = channelColor;
    context.font = "600 9px Roboto, system-ui, sans-serif";
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(kind === "one" ? "1" : "0", centerX, centerY);
  } else {
    context.moveTo(centerX - 3, centerY - 3);
    context.lineTo(centerX + 3, centerY + 3);
    context.moveTo(centerX + 3, centerY - 3);
    context.lineTo(centerX - 3, centerY + 3);
    context.stroke();
  }
  context.restore();
}

function drawRoundedRect(
  context: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
) {
  const right = x + width;
  const bottom = y + height;
  context.beginPath();
  context.moveTo(x + radius, y);
  context.lineTo(right - radius, y);
  context.quadraticCurveTo(right, y, right, y + radius);
  context.lineTo(right, bottom - radius);
  context.quadraticCurveTo(right, bottom, right - radius, bottom);
  context.lineTo(x + radius, bottom);
  context.quadraticCurveTo(x, bottom, x, bottom - radius);
  context.lineTo(x, y + radius);
  context.quadraticCurveTo(x, y, x + radius, y);
  context.closePath();
}
