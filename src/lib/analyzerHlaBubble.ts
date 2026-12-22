import type { DecodedFrame, HlaFrameSeverity } from "./api.ts";
import { analyzerBubbleLayout } from "./analyzerBubbleLayout.ts";
import { findAnalyzerFramePositionById } from "./analyzerFrameList.ts";

export const HLA_SPILLOVER_MAX_WIDTH_PX = 360;
export const HLA_SPILLOVER_GAP_PX = 6;
export const HLA_SPILLOVER_TEXT_PADDING_PX = 16;
export const HLA_MULTI_TEXT_PADDING_PX = 32;
export const HLA_INLINE_MIN_TEXT_WIDTH_PX = 14;
export const HLA_HOVER_DELAY_MS = 120;
export const HLA_POPOVER_HOVER_MAX_ITEMS = 4;
export const HLA_POPOVER_PINNED_MAX_ITEMS = 50;
export const HLA_POPOVER_MARGIN_PX = 8;
export const HLA_POPOVER_ANCHOR_GAP_PX = 8;
export const HLA_POPOVER_HOVER_MAX_WIDTH_PX = 380;
export const HLA_POPOVER_PINNED_MAX_WIDTH_PX = 440;

const NARROW_ASCII_CHARS = new Set([" ", ".", ",", ":", ";", "!", "|", "i", "I", "l", "1", "'", "`", "(", ")", "[", "]"]);
const MAX_HLA_MULTI_INLINE_LENGTH = 160;

export interface HlaTrackIdentity {
  hla?: unknown;
  analyzerTypeKey?: string;
  roleTitle?: string;
}

export interface HlaBubbleSpilloverInput {
  startSample: number;
  endSample: number;
  nextStartSample: number | null;
  viewportStart: number;
  viewportSamples: number;
  viewportWidthPx: number;
  labels: readonly string[];
  multi: boolean;
  resultCount: number;
  maxSpilloverWidthPx?: number;
}

export interface HlaBubbleSpilloverLayout {
  leftPx: number;
  spanWidthPx: number;
  visualWidthPx: number;
  overflowLeft: boolean;
  overflowRight: boolean;
  visible: boolean;
  isSpilling: boolean;
  isTruncated: boolean;
  inlineText: string;
}

export interface BubblePopoverItem {
  frameId: number | null;
  frameType: string;
  label: string;
  severity?: HlaFrameSeverity;
  startSample: number | null;
  endSample: number | null;
}

export interface BubblePopoverSourceAnalyzer {
  decodedFrames: DecodedFrame[];
  renderedTracks?: readonly { frames: readonly DecodedFrame[] }[];
}

export interface BubblePopoverPositionInput {
  anchorLeftPx: number;
  anchorWidthPx: number;
  anchorTopPx: number;
  anchorHeightPx: number;
  overlayWidthPx: number;
  overlayHeightPx: number;
  pinned: boolean;
  estimatedHeightPx?: number;
}

export interface BubblePopoverPosition {
  leftPx: number;
  topPx: number | null;
  bottomPx: number | null;
  placement: "above" | "below";
  widthPx: number;
  caretLeftPx: number;
}

export function isHlaAnalyzerTrack(source: HlaTrackIdentity): boolean {
  return (
    Boolean(source.hla) ||
    source.analyzerTypeKey?.toLowerCase() === "hla" ||
    source.roleTitle === "HLA"
  );
}

/**
 * Collapse multi-line HLA labels into a clean single-line summary for the inline
 * waveform pill, while the full original multi-line string stays intact for the
 * floating inspection card.
 */
export function normalizeHlaInlineText(label: string): string {
  const parts = label
    .split(/\r\n|\r|\n/)
    .map((line, index) => {
      const trimmed = line.trim();
      return index > 0 ? trimmed.replace(/^[•·]\s+/, "") : trimmed;
    })
    .filter((line) => line.length > 0);
  return parts.join(" · ");
}

/**
 * Heuristic pixel width for mixed ASCII + CJK/wide natural-language HLA text.
 */
export function estimateHlaTextWidthPx(text: string): number {
  let width = 0;
  for (let index = 0; index < text.length; index += 1) {
    const code = text.charCodeAt(index);
    if (code > 0x7f) {
      width += 11.5;
    } else if (NARROW_ASCII_CHARS.has(text[index])) {
      width += 4.2;
    } else {
      width += 6.8;
    }
  }
  return width;
}

export function buildHlaInlineSummary(
  labels: readonly string[],
  multi: boolean,
  resultCount: number,
): string {
  if (multi) {
    const parts: string[] = [];
    for (const label of labels) {
      const normalized = normalizeHlaInlineText(label);
      if (normalized) parts.push(normalized);
    }
    const suffix = labels.length < resultCount ? "…" : "";
    const joined = `${parts.join(" · ")}${suffix}`;
    return joined.length > MAX_HLA_MULTI_INLINE_LENGTH
      ? `${joined.slice(0, MAX_HLA_MULTI_INLINE_LENGTH)}…`
      : joined;
  }
  return normalizeHlaInlineText(labels[0] ?? "");
}

/**
 * Compute HLA pill geometry that preserves exact `[startSample, endSample]`
 * physical alignment (`spanWidthPx`) while allowing the text pill
 * (`visualWidthPx`) to borrow idle horizontal whitespace up to the next HLA
 * bubble's left edge.
 */
export function hlaBubbleSpilloverLayout(input: HlaBubbleSpilloverInput): HlaBubbleSpilloverLayout {
  const {
    startSample,
    endSample,
    nextStartSample,
    viewportStart,
    viewportSamples,
    viewportWidthPx,
    labels,
    multi,
    resultCount,
    maxSpilloverWidthPx = HLA_SPILLOVER_MAX_WIDTH_PX,
  } = input;

  const base = analyzerBubbleLayout(
    startSample,
    endSample,
    viewportStart,
    viewportSamples,
    viewportWidthPx,
  );
  const fullSummary = buildHlaInlineSummary(labels, multi, resultCount);

  if (!base.visible) {
    return {
      leftPx: base.leftPx,
      spanWidthPx: base.widthPx,
      visualWidthPx: base.widthPx,
      overflowLeft: base.overflowLeft,
      overflowRight: base.overflowRight,
      visible: false,
      isSpilling: false,
      isTruncated: false,
      inlineText: "",
    };
  }

  const samples = Math.max(1, viewportSamples);
  const width = Math.max(1, viewportWidthPx);
  const spanWidthPx = base.widthPx;
  const paddingPx = multi ? HLA_MULTI_TEXT_PADDING_PX : HLA_SPILLOVER_TEXT_PADDING_PX;
  const neededWidthPx =
    fullSummary.length > 0
      ? Math.ceil(estimateHlaTextWidthPx(fullSummary)) + paddingPx
      : spanWidthPx;
  const desiredWidthPx = Math.max(spanWidthPx, Math.min(maxSpilloverWidthPx, neededWidthPx));

  const viewportRightLimitPx = Math.max(base.leftPx + spanWidthPx, width - 2);
  let maxBeforeNextPx = viewportRightLimitPx - base.leftPx;
  if (nextStartSample !== null && Number.isFinite(nextStartSample)) {
    const nextLeftPx = ((nextStartSample - viewportStart) / samples) * width;
    maxBeforeNextPx = Math.max(spanWidthPx, nextLeftPx - base.leftPx - HLA_SPILLOVER_GAP_PX);
  }

  const availableWidthPx = Math.max(
    spanWidthPx,
    Math.min(viewportRightLimitPx - base.leftPx, maxBeforeNextPx),
  );
  const visualWidthPx = Math.max(spanWidthPx, Math.min(desiredWidthPx, availableWidthPx));
  const isSpilling = visualWidthPx > spanWidthPx + 1.5;
  const hasNewline = !multi && Boolean(labels[0] && /[\r\n]/.test(labels[0]));
  const isTruncated =
    neededWidthPx > visualWidthPx + 1 ||
    (multi && resultCount > 1) ||
    hasNewline;

  const inlineText = visualWidthPx < HLA_INLINE_MIN_TEXT_WIDTH_PX ? "" : fullSummary;

  return {
    leftPx: base.leftPx,
    spanWidthPx,
    visualWidthPx,
    overflowLeft: base.overflowLeft,
    overflowRight: base.overflowRight,
    visible: true,
    isSpilling,
    isTruncated,
    inlineText,
  };
}

export function shouldShowBubbleHoverCard({
  isHla,
  multi,
  labels,
  renderedText,
  isTruncated,
}: {
  isHla: boolean;
  multi: boolean;
  labels: readonly string[];
  renderedText: string;
  isTruncated: boolean;
}): boolean {
  if (isHla) {
    return labels.length > 0 || multi;
  }
  if (multi) return true;
  if (isTruncated) return true;
  const primary = labels[0] ?? "";
  if (!primary) return false;
  if (/[\r\n]/.test(primary)) return true;
  return renderedText.trim() !== primary.trim();
}

/**
 * Resolve frame entries belonging to a bubble interval `[frameBegin, frameEnd)`
 * so both hover previews and pinned MultiBubble cards display full untruncated
 * descriptions when decoded frames are available.
 */
export function resolveBubblePopoverItems({
  analyzer,
  frameBegin,
  frameEnd,
  fallbackLabels,
  resultCount,
  maxItems,
}: {
  analyzer: BubblePopoverSourceAnalyzer | null;
  frameBegin: number;
  frameEnd: number;
  fallbackLabels: readonly string[];
  resultCount: number;
  maxItems: number;
}): BubblePopoverItem[] {
  const limit = Math.max(1, maxItems);
  const collected: BubblePopoverItem[] = [];

  if (analyzer && frameEnd > frameBegin) {
    const decoded = analyzer.decodedFrames;
    if (decoded.length > 0) {
      let pos = findAnalyzerFramePositionById(decoded, frameBegin);
      if (pos < 0) {
        // Binary search for the first frame with frame_id >= frameBegin.
        let low = 0;
        let high = decoded.length;
        while (low < high) {
          const mid = (low + high) >>> 1;
          if (decoded[mid].frame_id < frameBegin) low = mid + 1;
          else high = mid;
        }
        pos = low;
      }
      for (let i = pos; i < decoded.length && collected.length < limit; i += 1) {
        const frame = decoded[i];
        if (frame.frame_id >= frameEnd) break;
        if (frame.frame_id < frameBegin) continue;
        collected.push({
          frameId: frame.frame_id,
          frameType: frame.frame_type ?? "",
          label: frame.label,
          severity: frame.rich_detail?.severity,
          startSample: frame.start_sample,
          endSample: frame.end_sample,
        });
      }
    }

    if (collected.length === 0 && analyzer.renderedTracks) {
      for (const track of analyzer.renderedTracks) {
        for (const frame of track.frames) {
          if (frame.frame_id < frameBegin || frame.frame_id >= frameEnd) continue;
          collected.push({
            frameId: frame.frame_id,
            frameType: frame.frame_type ?? "",
            label: frame.label,
            startSample: frame.start_sample,
            endSample: frame.end_sample,
          });
          if (collected.length >= limit) break;
        }
        if (collected.length > 0) break;
      }
    }
  }

  if (collected.length > 0) return collected;

  const fallbackCount = Math.min(limit, fallbackLabels.length);
  for (let index = 0; index < fallbackCount; index += 1) {
    const label = fallbackLabels[index];
    if (!label) continue;
    const guessedFrameId =
      frameEnd > frameBegin && frameBegin + index < frameEnd && resultCount === fallbackLabels.length
        ? frameBegin + index
        : null;
    collected.push({
      frameId: guessedFrameId,
      frameType: "",
      label,
      startSample: null,
      endSample: null,
    });
  }
  return collected;
}

/**
 * Anchor a floating popover cleanly below or above the target bubble while
 * clamping inside the overlay bounds.
 */
export function computeBubblePopoverPosition(
  input: BubblePopoverPositionInput,
): BubblePopoverPosition {
  const {
    anchorLeftPx,
    anchorWidthPx,
    anchorTopPx,
    anchorHeightPx,
    overlayWidthPx,
    overlayHeightPx,
    pinned,
    estimatedHeightPx = pinned ? 240 : 168,
  } = input;

  const overlayW = Math.max(120, overlayWidthPx);
  const overlayH = Math.max(120, overlayHeightPx);
  const maxCardWidth = pinned ? HLA_POPOVER_PINNED_MAX_WIDTH_PX : HLA_POPOVER_HOVER_MAX_WIDTH_PX;
  const widthPx = Math.max(
    180,
    Math.min(maxCardWidth, overlayW - HLA_POPOVER_MARGIN_PX * 2),
  );

  const clampedAnchorLeft = Math.max(0, Math.min(overlayW, anchorLeftPx));
  const anchorCenterPx = Math.max(
    HLA_POPOVER_MARGIN_PX,
    Math.min(overlayW - HLA_POPOVER_MARGIN_PX, clampedAnchorLeft + Math.min(anchorWidthPx, 120) / 2),
  );

  const maxLeft = Math.max(HLA_POPOVER_MARGIN_PX, overlayW - widthPx - HLA_POPOVER_MARGIN_PX);
  const leftPx = Math.max(HLA_POPOVER_MARGIN_PX, Math.min(maxLeft, clampedAnchorLeft));
  const caretLeftPx = Math.max(16, Math.min(widthPx - 16, anchorCenterPx - leftPx));

  const spaceBelow = overlayH - (anchorTopPx + anchorHeightPx + HLA_POPOVER_ANCHOR_GAP_PX) - HLA_POPOVER_MARGIN_PX;
  const spaceAbove = anchorTopPx - HLA_POPOVER_ANCHOR_GAP_PX - HLA_POPOVER_MARGIN_PX;

  const placeBelow = spaceBelow >= estimatedHeightPx || spaceBelow >= spaceAbove;
  if (placeBelow) {
    const rawTop = anchorTopPx + anchorHeightPx + HLA_POPOVER_ANCHOR_GAP_PX;
    const topPx = Math.max(HLA_POPOVER_MARGIN_PX, Math.min(overlayH - 72, rawTop));
    return {
      leftPx,
      topPx,
      bottomPx: null,
      placement: "below",
      widthPx,
      caretLeftPx,
    };
  }

  const rawBottom = overlayH - anchorTopPx + HLA_POPOVER_ANCHOR_GAP_PX;
  const bottomPx = Math.max(HLA_POPOVER_MARGIN_PX, Math.min(overlayH - 72, rawBottom));
  return {
    leftPx,
    topPx: null,
    bottomPx,
    placement: "above",
    widthPx,
    caretLeftPx,
  };
}
