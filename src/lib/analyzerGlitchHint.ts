import type { DecodedFrame } from "./api";
import type { UiAnalyzerInstance } from "./analyzers";

export interface I3cGlitchMitigationHint {
  currentSclNs: number;
  currentSdaNs: number;
  suggestedSclNs: number;
  suggestedSdaNs: number;
  errorKind: "incomplete_byte" | "parity" | "error";
}

function readNumericOption(
  options: Record<string, string | number | boolean> | undefined,
  key: string,
): number {
  const raw = options?.[key];
  if (typeof raw === "number" && Number.isFinite(raw) && raw >= 0) {
    return Math.round(raw);
  }
  if (typeof raw === "string") {
    const parsed = Number(raw.trim());
    if (Number.isFinite(parsed) && parsed >= 0) return Math.round(parsed);
  }
  return 0;
}

export function isI3cAnalyzer(
  analyzer: Pick<UiAnalyzerInstance, "type" | "nativeDecoderId" | "nativeProtocolName"> | null | undefined,
): boolean {
  if (!analyzer) return false;
  return (
    analyzer.nativeDecoderId?.toLowerCase() === "i3c" ||
    analyzer.nativeProtocolName?.toLowerCase() === "i3c" ||
    analyzer.type.toLowerCase() === "i3c"
  );
}

/**
 * Inspects a decoded I3C frame (or bubble tooltip text) for errors that are
 * commonly caused by narrow probing/bus glitches on SCL or SDA (incomplete SDR
 * bytes before Sr/STOP, parity mismatches) and returns a suggested software
 * glitch-filter step when filtering is off or still small.
 */
export function i3cGlitchMitigationHintForFrame(
  analyzer: Pick<UiAnalyzerInstance, "type" | "nativeDecoderId" | "nativeProtocolName" | "nativeOptions"> | null | undefined,
  frame: Pick<DecodedFrame, "frame_type" | "label" | "protocol_markers"> | null | undefined,
): I3cGlitchMitigationHint | null {
  if (!isI3cAnalyzer(analyzer) || !frame) return null;

  const frameType = (frame.frame_type ?? "").toLowerCase();
  const label = frame.label ?? "";
  const lowerLabel = label.toLowerCase();
  const hasParityMarker = (frame.protocol_markers ?? []).some(
    (marker) => marker.kind === "i3c_parity_error",
  );

  let errorKind: I3cGlitchMitigationHint["errorKind"] | null = null;
  if (
    lowerLabel.includes("before a complete sdr byte") ||
    lowerLabel.includes("incomplete sdr")
  ) {
    errorKind = "incomplete_byte";
  } else if (
    hasParityMarker ||
    lowerLabel.includes("parity_ok=false") ||
    lowerLabel.includes("parity error") ||
    lowerLabel.includes("bad parity")
  ) {
    errorKind = "parity";
  } else if (frameType === "error" || lowerLabel.includes("[error]")) {
    errorKind = "error";
  }

  if (!errorKind) return null;

  const currentSclNs = readNumericOption(analyzer?.nativeOptions, "scl_glitch_filter_ns");
  const currentSdaNs = readNumericOption(analyzer?.nativeOptions, "sda_glitch_filter_ns");
  const suggestedSclNs = nextGlitchFilterStepNs(currentSclNs);
  const suggestedSdaNs = nextGlitchFilterStepNs(currentSdaNs);

  return {
    currentSclNs,
    currentSdaNs,
    suggestedSclNs,
    suggestedSdaNs,
    errorKind,
  };
}

/**
 * Lightweight text-only check used by waveform bubble tooltips where only the
 * formatted bubble label and protocol name are in scope.
 */
export function i3cBubbleHasGlitchErrorText(protocol: string | undefined, text: string): boolean {
  if (!protocol || protocol.toLowerCase() !== "i3c") return false;
  const lower = text.toLowerCase();
  return (
    lower.includes("before a complete sdr byte") ||
    lower.includes("parity_ok=false") ||
    lower.includes("parity error") ||
    lower.includes("bad parity") ||
    lower.includes("[error]") ||
    lower.startsWith("error")
  );
}

export function nextGlitchFilterStepNs(currentNs: number): number {
  const clamped = Math.max(0, Math.round(currentNs));
  if (clamped < 10) return 10;
  if (clamped < 20) return 20;
  if (clamped < 40) return 40;
  return Math.min(100, clamped + 20);
}

export interface I3cGlitchBanner {
  analyzerId: string;
  analyzerName: string;
  dismissKey: string;
  errorCount: number;
  currentSclNs: number;
  suggestedSclNs: number;
  firstErrorFrameIndex: number | null;
  firstErrorStartSample: number | null;
  firstErrorEndSample: number | null;
}

/**
 * Finds the first I3C analyzer whose decoded output shows narrow-glitch
 * symptoms (framing / incomplete-byte errors or parity errors) while SCL glitch
 * filtering is still disabled (0 ns), so the waveform overlay can display a
 * non-blocking software-workaround hint bubble.
 */
export function detectI3cGlitchHintBanner(
  analyzers: readonly Pick<
    UiAnalyzerInstance,
    | "id"
    | "name"
    | "type"
    | "nativeDecoderId"
    | "nativeProtocolName"
    | "nativeOptions"
    | "decodedFrames"
    | "renderedTracks"
    | "decodedDecodeSignature"
  >[],
): I3cGlitchBanner | null {
  for (const analyzer of analyzers) {
    if (!isI3cAnalyzer(analyzer)) continue;
    const currentSclNs = readNumericOption(analyzer.nativeOptions, "scl_glitch_filter_ns");
    if (currentSclNs > 0) continue;

    let errorCount = 0;
    let firstErrorFrameIndex: number | null = null;
    let firstErrorStartSample: number | null = null;
    let firstErrorEndSample: number | null = null;

    if (analyzer.decodedFrames.length > 0) {
      for (let i = 0; i < analyzer.decodedFrames.length; i++) {
        const frame = analyzer.decodedFrames[i];
        if (!i3cGlitchMitigationHintForFrame(analyzer, frame)) continue;
        errorCount += 1;
        if (firstErrorFrameIndex === null) {
          firstErrorFrameIndex = frame.frame_id ?? i;
          firstErrorStartSample = frame.start_sample;
          firstErrorEndSample = frame.end_sample;
        }
      }
    } else {
      for (const track of analyzer.renderedTracks) {
        for (const frame of track.frames ?? []) {
          if (!i3cGlitchMitigationHintForFrame(analyzer, frame)) continue;
          errorCount += 1;
          if (firstErrorFrameIndex === null) {
            firstErrorFrameIndex = frame.frame_id;
            firstErrorStartSample = frame.start_sample;
            firstErrorEndSample = frame.end_sample;
          }
        }
        if (errorCount === 0) {
          for (const marker of track.protocol_markers ?? []) {
            if (marker.kind === "i3c_parity_error") {
              errorCount += 1;
            }
          }
        }
        if (errorCount === 0) {
          for (const bubble of track.bubbles ?? []) {
            const firstText = bubble.display_text[0] ?? "";
            if (!i3cBubbleHasGlitchErrorText("i3c", firstText)) continue;
            errorCount += 1;
            if (firstErrorFrameIndex === null) {
              firstErrorFrameIndex = bubble.frame_id_interval.begin;
              firstErrorStartSample = bubble.start_sample;
              firstErrorEndSample = bubble.end_sample;
            }
          }
        }
      }
    }

    if (errorCount === 0) continue;
    const suggestedSclNs = nextGlitchFilterStepNs(currentSclNs);
    return {
      analyzerId: analyzer.id,
      analyzerName: analyzer.name,
      dismissKey: `${analyzer.id}:${analyzer.decodedDecodeSignature}:${errorCount}`,
      errorCount,
      currentSclNs,
      suggestedSclNs,
      firstErrorFrameIndex,
      firstErrorStartSample,
      firstErrorEndSample,
    };
  }
  return null;
}
