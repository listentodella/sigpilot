import { CSSProperties, MouseEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  Crosshair,
  Table2,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { AnalyzerFrameRef, AnalyzerTrackWindow, HlaFrameSeverity, WaveformTile } from "../lib/api";
import {
  AnalyzerStructuredFields,
  SafeMarkdownView,
  severityDisplayLabel,
} from "./SafeMarkdownView";
import { analyzerBubbleLayout } from "../lib/analyzerBubbleLayout";
import {
  analyzerFrameDetailNeighbors,
  findAnalyzerDecodedFrame,
  formatAnalyzerFrameSeconds,
  resolveAnalyzerFrameDetail,
} from "../lib/analyzerFrameDetail";
import {
  detectI3cGlitchHintBanner,
  i3cBubbleHasGlitchErrorText,
} from "../lib/analyzerGlitchHint";
import {
  HLA_HOVER_DELAY_MS,
  HLA_POPOVER_HOVER_MAX_ITEMS,
  HLA_POPOVER_PINNED_MAX_ITEMS,
  computeBubblePopoverPosition,
  hlaBubbleSpilloverLayout,
  isHlaAnalyzerTrack,
  resolveBubblePopoverItems,
  shouldShowBubbleHoverCard,
  type BubblePopoverItem,
} from "../lib/analyzerHlaBubble";
import {
  ANALYZER_BUBBLES_HEIGHT_PX,
  ANALYZER_BUBBLES_PADDING_PX,
  ANALYZER_STRIP_HEIGHT_PX,
  AnalyzerChannelRole,
  UiAnalyzerInstance,
  analyzerBubbleRoles,
  analyzerMarkerRoles,
  formatAnalyzerText,
} from "../lib/analyzers";
import { useSessionViewport } from "../lib/useSessionViewport";
import { useSessionFrameState } from "../lib/useFrameState";
import { saleaeLegacyChannelColor } from "../lib/saleaeChannelColors";
import { activeUiTheme, activeWaveformThemeColors } from "../lib/themes";
import { SALEAE_ROW_V2_SPACING_PX } from "../lib/saleaeChannelLayout";
import {
  mergeSortedSamples,
  nearestSortedSample,
  visibleAnalyzerMarkerSamples,
  visibleAnalyzerProtocolMarkers,
} from "../lib/analyzerMarkers";
import { drawProtocolMarker, type ProtocolMarkerPalette } from "../lib/analyzerMarkerDrawing";
import {
  analyzerBubbleKey,
  paddedAnalyzerBubbleRange,
  type AnalyzerBubbleKeyTrack,
  visibleAnalyzerBubbleKeys,
  visibleAnalyzerBubbleRange,
} from "../lib/analyzerBubbleVisibility";
import { traceAnalyzerPerformance } from "../lib/analyzerPerformance";

const APPROXIMATE_CHARACTER_WIDTH_PX = 6;
const BUBBLE_EDGE_ARROW_WIDTH_PX = 3;
const MAX_MULTI_BUBBLE_COUNT = 99;
const MAX_MULTI_BUBBLE_TEXT_LENGTH = 200;
const EMPTY_EDGE_SAMPLES: number[] = [];
const EMPTY_FORMATTED_BUBBLE_TEXT: string[] = [];
const FORMATTED_BUBBLE_TEXT_CACHE = new WeakMap<string[], Map<string, string[]>>();
const MERGED_EDGE_SAMPLE_CACHE = new WeakMap<WaveformTile["channels"][number], number[]>();
const QUOTED_HEX_LABEL_PATTERN = /^'(.+)'\s+(0x[0-9A-F]+)$/i;

interface AnalyzerBubbleTrack {
  analyzerId: string;
  analyzerName: string;
  analyzerTypeKey: string;
  color: string;
  displayRadix: UiAnalyzerInstance["displayRadix"];
  highlightedFrameIndex: number | null;
  isHla: boolean;
  key: string;
  nativeDecoderKey: string;
  role: AnalyzerChannelRole;
  window: AnalyzerTrackWindow | null;
}

interface BubblePopoverTarget {
  analyzerId: string;
  analyzerName: string;
  bubbleKey: string;
  channel: number;
  color: string;
  endSample: number;
  fallbackLabels: string[];
  frameBegin: number;
  frameEnd: number;
  glitchHintLine: string;
  isHla: boolean;
  multi: boolean;
  parentCluster?: BubblePopoverTarget | null;
  resultCount: number;
  severity?: HlaFrameSeverity;
  startSample: number;
  trackIndex: number;
  trackKey: string;
}

interface AnalyzerMarkerTrack {
  analyzerId: string;
  edgeType: "rising" | "falling";
  key: string;
  role: AnalyzerChannelRole;
}

interface AnalyzerProtocolMarkerTrack {
  analyzerId: string;
  analyzerTypeKey: string;
  channel: number;
  markers: AnalyzerTrackWindow["protocol_markers"];
  nativeDecoderKey: string;
}

interface AnalyzerProtocolMarkerSource {
  analyzerTypeKey: string;
  nativeDecoderKey: string;
}

interface AnalyzerBubbleElementBinding {
  endSample: number;
  element: HTMLButtonElement;
  isHla: boolean;
  labels: string[];
  lastDisplay?: string;
  lastOverflowLeft?: boolean;
  lastOverflowRight?: boolean;
  lastSpilling?: boolean;
  lastSpanWidthStyle?: string;
  lastText?: string;
  lastTransform?: string;
  lastWidthStyle?: string;
  multi: boolean;
  nextStartSample: number | null;
  resultCount: number;
  startSample: number;
  textElement: HTMLElement | null;
}

interface AnalyzerBubblesOverlayProps {
  analyzers: UiAnalyzerInstance[];
  rowHeights: number[];
  rowTopInsets: number[];
  sampleRateHz?: number;
  sessionId?: string;
  tile: WaveformTile | null;
  themeRevision?: number;
  viewportSamples: number;
  viewportStart: number;
  visibleChannelIndexes: number[];
  onGoToFrame: (analyzerId: string, frameIndex: number, frame?: AnalyzerFrameRef) => void;
  onOpenTableFrame: (analyzerId: string, frameIndex: number) => void;
  onSelectFrame: (analyzerId: string, frameIndex: number) => void;
  onAnalyzerError?: (message: string) => void;
  onZoomBubble: (analyzerId: string, startSample: number, endSample: number, frameIndex: number) => void;
}

interface BubbleDomViewport {
  samples: number;
  start: number;
}

export function AnalyzerBubblesOverlay({
  analyzers,
  rowHeights,
  rowTopInsets,
  sampleRateHz,
  sessionId,
  tile,
  themeRevision = 0,
  viewportSamples: viewportSamplesProp,
  viewportStart: viewportStartProp,
  visibleChannelIndexes,
  onGoToFrame,
  onOpenTableFrame,
  onSelectFrame,
  onZoomBubble,
  onAnalyzerError,
}: AnalyzerBubblesOverlayProps) {
  const { t: analyzerT } = useTranslation("analyzers");
  // Once the workbench has wired this session into the backend frame loop, the
  // analyzer tracks arrive on every frame — already aggregated for the viewport
  // that frame was rendered for. Reading them from the loop is what keeps the
  // bubble aggregation in step with a zoom instead of trailing it by a whole
  // request round trip, which is what made the bubbles look wrong while moving.
  const frameState = useSessionFrameState(sessionId);
  const liveFrame = frameState?.ready ? frameState : null;
  const analyzerErrorMessage = useMemo(
    () => liveFrame?.analyzers.find((result) => result.error)?.error ?? null,
    [liveFrame],
  );
  const reportedAnalyzerErrorRef = useRef<string | null>(null);
  useEffect(() => {
    if (!analyzerErrorMessage || reportedAnalyzerErrorRef.current === analyzerErrorMessage) return;
    reportedAnalyzerErrorRef.current = analyzerErrorMessage;
    onAnalyzerError?.(analyzerErrorMessage);
  }, [analyzerErrorMessage, onAnalyzerError]);
  const effectiveAnalyzers = useMemo(() => {
    if (!liveFrame || liveFrame.analyzers.length === 0) return analyzers;
    // A failed analyzer reports no tracks; keeping the previous ones avoids
    // blanking a row that is still showing its last good bubbles.
    const tracksById = new Map<string, AnalyzerTrackWindow[]>(
      liveFrame.analyzers
        .filter((result) => !result.error)
        .map((result) => [result.analyzer_id, result.tracks] as const),
    );
    return analyzers.map((analyzer) => {
      const tracks = tracksById.get(analyzer.id);
      return tracks ? { ...analyzer, renderedTracks: tracks } : analyzer;
    });
  }, [analyzers, liveFrame]);
  const effectiveTile = liveFrame?.tile ?? tile;

  // The overlay draws its own lightweight preview while the viewport is moving.
  // Reading the live viewport keeps that preview locked to the waveform instead
  // of trailing it by one workbench render.
  const liveViewport = useSessionViewport(sessionId, viewportStartProp, viewportSamplesProp);
  const viewportStart = liveFrame ? liveFrame.view.start_sample : liveViewport.start;
  const viewportSamples = liveFrame ? liveFrame.view.samples : liveViewport.samples;
  const overlayRef = useRef<HTMLDivElement>(null);
  const bubbleElementsRef = useRef(new Map<string, AnalyzerBubbleElementBinding>());
  const visibleBubbleKeysRef = useRef(new Set<string>());
  const callbacksRef = useRef({ onGoToFrame, onOpenTableFrame, onSelectFrame, onZoomBubble });
  callbacksRef.current = { onGoToFrame, onOpenTableFrame, onSelectFrame, onZoomBubble };
  const [overlayWidth, setOverlayWidth] = useState(1);
  const [overlayHeight, setOverlayHeight] = useState(1);
  const [bubbleDomViewport, setBubbleDomViewport] = useState<BubbleDomViewport>(() => ({
    samples: Math.max(1, viewportSamples),
    start: viewportStart,
  }));
  const [hoveredTrackKey, setHoveredTrackKey] = useState<string | null>(null);
  const [hoverPopover, setHoverPopover] = useState<BubblePopoverTarget | null>(null);
  const [pinnedPopover, setPinnedPopover] = useState<BubblePopoverTarget | null>(null);
  const [copiedPopoverKey, setCopiedPopoverKey] = useState<string>("");
  const hoverTimerRef = useRef<number | null>(null);
  const copiedTimerRef = useRef<number | null>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const pinnedPopoverRef = useRef<BubblePopoverTarget | null>(null);
  pinnedPopoverRef.current = pinnedPopover;
  const [dismissedGlitchHintKey, setDismissedGlitchHintKey] = useState<string | null>(null);
  const i3cGlitchBanner = useMemo(
    () => detectI3cGlitchHintBanner(effectiveAnalyzers),
    [effectiveAnalyzers],
  );
  const visibleGlitchBanner =
    i3cGlitchBanner && i3cGlitchBanner.dismissKey !== dismissedGlitchHintKey
      ? i3cGlitchBanner
      : null;
  const rowTops = useMemo(() => {
    let top = 0;
    return rowHeights.map((height) => {
      const current = top;
      top += height + SALEAE_ROW_V2_SPACING_PX;
      return current;
    });
  }, [rowHeights]);
  const bubbleTracks = useStableAnalyzerBubbleTracks(effectiveAnalyzers);
  const bubbleTracksByChannel = useMemo(() => {
    const tracksByChannel = new Map<number, AnalyzerBubbleTrack[]>();
    bubbleTracks.forEach((track) => {
      const tracks = tracksByChannel.get(track.role.channel);
      if (tracks) tracks.push(track);
      else tracksByChannel.set(track.role.channel, [track]);
    });
    return tracksByChannel;
  }, [bubbleTracks]);
  const markerTracks = useStableAnalyzerMarkerTracks(effectiveAnalyzers);
  const protocolMarkerTracks = useStableAnalyzerProtocolMarkerTracks(effectiveAnalyzers);
  const tileChannels = useMemo(
    () => new Map((effectiveTile?.channels ?? []).map((channel) => [channel.channel, channel])),
    [effectiveTile],
  );
  const visibleChannelRows = useMemo(
    () => new Map(visibleChannelIndexes.map((channel, rowIndex) => [channel, rowIndex])),
    [visibleChannelIndexes],
  );
  const nativeMarkerChannels = useMemo(
    () =>
      new Set(
        protocolMarkerTracks.map((track) => `${track.analyzerId}:${track.channel}`),
      ),
    [protocolMarkerTracks],
  );
  useEffect(() => {
    const overlay = overlayRef.current;
    if (!overlay) return;
    const updateSize = () => {
      setOverlayWidth(Math.max(1, overlay.clientWidth));
      setOverlayHeight(Math.max(1, overlay.clientHeight));
    };
    const observer = new ResizeObserver(updateSize);
    observer.observe(overlay);
    updateSize();
    return () => observer.disconnect();
  }, []);

  const cancelHoverPopover = useCallback((bubbleKey?: string) => {
    if (hoverTimerRef.current !== null) {
      window.clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = null;
    }
    setHoverPopover((current) => {
      if (!current) return null;
      if (bubbleKey && current.bubbleKey !== bubbleKey) return current;
      return null;
    });
  }, []);

  const scheduleHoverPopover = useCallback((target: BubblePopoverTarget) => {
    if (hoverTimerRef.current !== null) {
      window.clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = null;
    }
    if (pinnedPopoverRef.current?.bubbleKey === target.bubbleKey) return;
    hoverTimerRef.current = window.setTimeout(() => {
      hoverTimerRef.current = null;
      if (pinnedPopoverRef.current?.bubbleKey === target.bubbleKey) return;
      setHoverPopover(target);
    }, HLA_HOVER_DELAY_MS);
  }, []);

  useEffect(
    () => () => {
      if (hoverTimerRef.current !== null) window.clearTimeout(hoverTimerRef.current);
      if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current);
    },
    [],
  );

  // Dismiss ephemeral hover preview immediately while panning/zooming.
  useEffect(() => {
    cancelHoverPopover();
  }, [cancelHoverPopover, viewportSamples, viewportStart]);

  // Clear pinned popover if its analyzer was deleted.
  useEffect(() => {
    if (!pinnedPopover) return;
    if (!effectiveAnalyzers.some((item) => item.id === pinnedPopover.analyzerId)) {
      setPinnedPopover(null);
    }
  }, [effectiveAnalyzers, pinnedPopover]);

  // Escape or clicking outside dismisses the pinned HLA inspection card.
  useEffect(() => {
    if (!pinnedPopover) return;
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.stopPropagation();
        setPinnedPopover(null);
      }
    }
    function handlePointerDown(event: PointerEvent) {
      const target = event.target as HTMLElement | null;
      if (!target) return;
      if (popoverRef.current?.contains(target)) return;
      if (target.closest(".analyzerBubble.hla")) return;
      setPinnedPopover(null);
    }
    document.addEventListener("keydown", handleKeyDown);
    document.addEventListener("pointerdown", handlePointerDown, true);
    return () => {
      document.removeEventListener("keydown", handleKeyDown);
      document.removeEventListener("pointerdown", handlePointerDown, true);
    };
  }, [pinnedPopover]);

  // `bubbleDomViewport` decides *which* bubbles have an element, and nothing
  // else: geometry and text are written imperatively every frame. Rebuilding the
  // element set is the expensive part, so it is refreshed only once the viewport
  // leaves the comfortable middle of the current window. Freezing it during a
  // gesture — as this used to — is what made the DOM reappear one frame with
  // stale sizes.
  useEffect(() => {
    const samples = Math.max(1, viewportSamples);
    setBubbleDomViewport((current) => {
      const insideMiddle =
        viewportStart >= current.start + current.samples * 0.25 &&
        viewportStart + samples <= current.start + current.samples * 0.75;
      // The window also has to stay at the right scale. Zooming out widens the
      // viewport past a window sized for the old zoom, and any bubble beyond it
      // would have no element until the next refresh — a visible gap.
      const sameScale = Math.abs(samples * 3 - current.samples) <= current.samples * 0.25;
      if (insideMiddle && sameScale) return current;
      // Re-centre with a viewport of padding on each side.
      return { samples: samples * 3, start: viewportStart - samples };
    });
  }, [viewportSamples, viewportStart]);

  useEffect(() => {
    if (!hoveredTrackKey) return;
    function handleKeyDown(event: KeyboardEvent) {
      if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
      const track = bubbleTracks.find((item) => item.key === hoveredTrackKey);
      if (!track) return;
      const frameWindow = track.window;
      const frame =
        event.key === "ArrowLeft"
          ? frameWindow?.previous_frame_ref ?? frameWindow?.previous_frame ?? null
          : event.key === "ArrowRight"
            ? frameWindow?.next_frame_ref ?? frameWindow?.next_frame ?? null
            : null;
      if (frame === null) return;
      event.preventDefault();
      callbacksRef.current.onGoToFrame(track.analyzerId, frame.frame_id, frame);
    }
    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [bubbleTracks, hoveredTrackKey]);

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => {
      const started = performance.now();
      const overlay = overlayRef.current;
      if (!overlay) return;
      const width = Math.max(1, overlay.clientWidth);
      const samples = Math.max(1, viewportSamples);
      const nextVisibleKeys = visibleBubbleElementKeys(
        bubbleTracksByChannel,
        visibleChannelIndexes,
        viewportStart,
        samples,
      );
      const keysToUpdate = new Set(nextVisibleKeys);
      visibleBubbleKeysRef.current.forEach((key) => keysToUpdate.add(key));

      keysToUpdate.forEach((key) => {
        const binding = bubbleElementsRef.current.get(key);
        if (!binding) return;
        const {
          endSample,
          element,
          isHla,
          labels,
          multi,
          nextStartSample,
          resultCount,
          startSample,
          textElement,
        } = binding;
        if (!nextVisibleKeys.has(key)) {
          if (binding.lastDisplay !== "none") {
            element.style.display = "none";
            binding.lastDisplay = "none";
          }
          return;
        }
        if (isHla) {
          const hlaLayout = hlaBubbleSpilloverLayout({
            startSample,
            endSample,
            nextStartSample,
            viewportStart,
            viewportSamples: samples,
            viewportWidthPx: width,
            labels,
            multi,
            resultCount,
          });
          const display = hlaLayout.visible ? "flex" : "none";
          if (binding.lastDisplay !== display) {
            element.style.display = display;
            binding.lastDisplay = display;
          }
          if (!hlaLayout.visible) return;
          const transform = `translate3d(${hlaLayout.leftPx}px, 0, 0)`;
          const widthStyle = `${hlaLayout.visualWidthPx}px`;
          const spanWidthStyle = `${hlaLayout.spanWidthPx}px`;
          if (binding.lastTransform !== transform) {
            element.style.transform = transform;
            binding.lastTransform = transform;
          }
          if (binding.lastWidthStyle !== widthStyle) {
            element.style.width = widthStyle;
            binding.lastWidthStyle = widthStyle;
          }
          if (binding.lastSpanWidthStyle !== spanWidthStyle) {
            element.style.setProperty("--hla-span-width", spanWidthStyle);
            binding.lastSpanWidthStyle = spanWidthStyle;
          }
          if (binding.lastSpilling !== hlaLayout.isSpilling) {
            element.classList.toggle("spilling", hlaLayout.isSpilling);
            binding.lastSpilling = hlaLayout.isSpilling;
          }
          if (binding.lastOverflowLeft !== hlaLayout.overflowLeft) {
            element.classList.toggle("overflowLeft", hlaLayout.overflowLeft);
            binding.lastOverflowLeft = hlaLayout.overflowLeft;
          }
          if (binding.lastOverflowRight !== hlaLayout.overflowRight) {
            element.classList.toggle("overflowRight", hlaLayout.overflowRight);
            binding.lastOverflowRight = hlaLayout.overflowRight;
          }
          if (binding.lastText !== hlaLayout.inlineText) {
            if (textElement) textElement.textContent = hlaLayout.inlineText;
            binding.lastText = hlaLayout.inlineText;
          }
          return;
        }

        const layout = analyzerBubbleLayout(startSample, endSample, viewportStart, samples, width);
        const { overflowLeft, overflowRight, visible } = layout;
        const display = visible ? "flex" : "none";
        if (binding.lastDisplay !== display) {
          element.style.display = display;
          binding.lastDisplay = display;
        }
        if (!visible) return;
        const bubbleWidth = layout.widthPx;
        const transform = `translate3d(${layout.leftPx}px, 0, 0)`;
        const widthStyle = `${bubbleWidth}px`;
        if (binding.lastTransform !== transform) {
          element.style.transform = transform;
          binding.lastTransform = transform;
        }
        if (binding.lastWidthStyle !== widthStyle) {
          element.style.width = widthStyle;
          binding.lastWidthStyle = widthStyle;
        }
        if (binding.lastOverflowLeft !== overflowLeft) {
          element.classList.toggle("overflowLeft", overflowLeft);
          binding.lastOverflowLeft = overflowLeft;
        }
        if (binding.lastOverflowRight !== overflowRight) {
          element.classList.toggle("overflowRight", overflowRight);
          binding.lastOverflowRight = overflowRight;
        }

        const arrowWidth =
          (overflowLeft ? BUBBLE_EDGE_ARROW_WIDTH_PX : 0) +
          (overflowRight ? BUBBLE_EDGE_ARROW_WIDTH_PX : 0);
        const nextText = multi
          ? multiBubbleTextFromValues(labels, resultCount, bubbleWidth - 28)
          : bestFrameText(labels, bubbleWidth - arrowWidth - 6);
        if (binding.lastText !== nextText) {
          if (textElement) textElement.textContent = nextText;
          binding.lastText = nextText;
        }
      });
      visibleBubbleKeysRef.current = nextVisibleKeys;
      traceAnalyzerPerformance(
        "bubble_dom_update",
        started,
        `elements=${bubbleElementsRef.current.size} visible=${nextVisibleKeys.size} updated=${keysToUpdate.size}`,
      );
    });
    return () => window.cancelAnimationFrame(frame);
  }, [
    overlayWidth,
    viewportSamples,
    viewportStart,
    bubbleTracksByChannel,
    visibleChannelIndexes,
  ]);

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => {
      const started = performance.now();
      const overlay = overlayRef.current;
      const canvas = overlay?.querySelector<HTMLCanvasElement>(".analyzerMarkersCanvas");
      if (!overlay || !canvas) return;
      const width = Math.max(1, overlay.clientWidth);
      const height = Math.max(1, overlay.clientHeight);
      const dpr = window.devicePixelRatio || 1;
      const pixelWidth = Math.max(1, Math.floor(width * dpr));
      const pixelHeight = Math.max(1, Math.floor(height * dpr));
      if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
        canvas.width = pixelWidth;
        canvas.height = pixelHeight;
      }
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;

      const context = canvas.getContext("2d");
      if (!context) return;
      context.clearRect(0, 0, pixelWidth, pixelHeight);
      context.save();
      context.scale(dpr, dpr);
      context.lineWidth = 1;
      context.globalAlpha = 0.96;
      context.shadowColor = "rgba(0, 0, 0, 0.45)";
      context.shadowBlur = 1;
      context.shadowOffsetY = 1;

      const viewStart = viewportStart;
      const viewSamples = Math.max(1, viewportSamples);
      const theme = activeUiTheme();
      const markerPalette: ProtocolMarkerPalette = {
        start: theme.cssVars["--positive"],
        stop: theme.cssVars["--yellow"],
        error: theme.cssVars["--red"],
        background: activeWaveformThemeColors().background,
      };
      // Bubbles are always drawn as DOM. Logic has a single rendering path for
      // them, and the canvas preview this replaced was the reason the text sat
      // left-aligned while the viewport moved and snapped to centred once it
      // stopped: the preview and the DOM disagreed about alignment.
      markerTracks.forEach((track) => {
        if (nativeMarkerChannels.has(`${track.analyzerId}:${track.role.channel}`)) return;
        const rowIndex = visibleChannelRows.get(track.role.channel);
        if (rowIndex === undefined) return;
        const channel = tileChannels.get(track.role.channel);
        if (!channel) return;
        const edgeSamples = track.edgeType === "rising" ? channel.rising_edges : channel.falling_edges;
        if (edgeSamples.length === 0) return;
        const inset = Math.max(0, rowTopInsets[rowIndex] ?? 0);
        const trackHeight = Math.max(1, rowHeights[rowIndex] - inset);
        const centerY = rowTops[rowIndex] + inset + trackHeight / 2;
        context.fillStyle = saleaeLegacyChannelColor(track.role.channel);
        context.strokeStyle = context.fillStyle;
        const markerSamples = visibleAnalyzerMarkerSamples(edgeSamples, viewStart, viewSamples, width);
        for (const sample of markerSamples) {
          const left = ((sample - viewStart) / viewSamples) * width;
          drawAnalyzerMarker(context, left, centerY, track.edgeType);
        }
      });
      protocolMarkerTracks.forEach((track) => {
        const rowIndex = visibleChannelRows.get(track.channel);
        if (rowIndex === undefined) return;
        const channel = tileChannels.get(track.channel);
        const inset = Math.max(0, rowTopInsets[rowIndex] ?? 0);
        const trackHeight = Math.max(1, rowHeights[rowIndex] - inset);
        const centerY = rowTops[rowIndex] + inset + trackHeight / 2;
        const visibleMarkers = visibleAnalyzerProtocolMarkers(
          track.markers,
          viewStart,
          viewSamples,
          width,
        );
        const orderedMarkers =
          visibleMarkers.length > 1 && visibleMarkers.some((marker) => protocolMarkerDrawOrder(marker.kind) > 0)
            ? [...visibleMarkers].sort(
                (left, right) => protocolMarkerDrawOrder(left.kind) - protocolMarkerDrawOrder(right.kind),
              )
            : visibleMarkers;
        for (const marker of orderedMarkers) {
          const edgeSamples = protocolMarkerEdgeSamples(
            track,
            marker.kind,
            channel,
          );
          const sample = snapProtocolMarkerToEdge(marker.kind, marker.sample, edgeSamples);
          const left = crispAnalyzerMarkerX(((sample - viewStart) / viewSamples) * width);
          drawProtocolMarker(
            context,
            left,
            centerY,
            marker.kind,
            saleaeLegacyChannelColor(track.channel),
            markerPalette,
          );
        }
      });
      context.restore();
      traceAnalyzerPerformance("marker_canvas_update", started);
    });
    return () => window.cancelAnimationFrame(frame);
  }, [
    bubbleTracksByChannel,
    markerTracks,
    nativeMarkerChannels,
    overlayWidth,
    protocolMarkerTracks,
    rowHeights,
    rowTopInsets,
    rowTops,
    tileChannels,
    viewportSamples,
    viewportStart,
    visibleChannelIndexes,
    visibleChannelRows,
    themeRevision,
  ]);

  const pinnedBubbleKey = pinnedPopover?.bubbleKey ?? null;

  const renderedContent = useMemo(
    () => (
      <>
        {visibleChannelIndexes.flatMap((channel, rowIndex) => {
          const channelTracks = bubbleTracksByChannel.get(channel) ?? [];
          return channelTracks.map((track, trackIndex) => {
            const frameWindow = track.window;
            const bubbles = frameWindow?.bubbles ?? [];
            // The window already carries a viewport of padding on each side, so
            // it is used as-is: this decides which bubbles get an element, and
            // nothing about where they sit.
            const [renderStartIndex, renderEndIndex] = paddedAnalyzerBubbleRange(
              bubbles,
              bubbleDomViewport.start,
              bubbleDomViewport.samples,
              0,
            );
            const renderedBubbles = bubbles.slice(renderStartIndex, renderEndIndex);
            const previousFrame = frameWindow?.previous_frame_ref ?? frameWindow?.previous_frame ?? null;
            const nextFrame = frameWindow?.next_frame_ref ?? frameWindow?.next_frame ?? null;
            const previousIndex = previousFrame?.frame_id ?? null;
            const nextIndex = nextFrame?.frame_id ?? null;
            const hovered = hoveredTrackKey === track.key;

            return (
              <div
                className={`analyzerBubbleStrip${track.isHla ? " hla" : ""}`}
                data-analyzer-track={track.key}
                data-bubble-count={bubbles.length}
                data-first-bubble-start={bubbles[0]?.start_sample ?? ""}
                data-is-hla={track.isHla ? "true" : "false"}
                data-last-bubble-end={bubbles[bubbles.length - 1]?.end_sample ?? ""}
                data-rendered-bubble-count={renderedBubbles.length}
                data-window-state={frameWindow ? "ready" : "pending"}
                key={track.key}
                onMouseEnter={() => setHoveredTrackKey(track.key)}
                onMouseLeave={() =>
                  setHoveredTrackKey((current) => (current === track.key ? null : current))
                }
                style={{
                  top:
                    rowTops[rowIndex] +
                    trackIndex * ANALYZER_STRIP_HEIGHT_PX +
                    ANALYZER_BUBBLES_PADDING_PX,
                }}
              >
                {renderedBubbles.map((bubble, localIndex) => {
                  // Built against the *live* viewport, not the element window.
                  // The window is deliberately wider than the screen, so using
                  // it here would place every bubble at a fraction of its real
                  // position until the update effect ran — a visible flash on
                  // every rebuild.
                  const viewSamples = Math.max(1, viewportSamples);
                  const firstFrameIndex = bubble.frame_id_interval.begin;
                  const multi = bubble.type === "MultiBubble" || bubble.result_count > 1;
                  const highlighted =
                    track.highlightedFrameIndex !== null &&
                    track.highlightedFrameIndex >= bubble.frame_id_interval.begin &&
                    track.highlightedFrameIndex < bubble.frame_id_interval.end;
                  const formattedDisplayText = formattedBubbleDisplayText(
                    bubble.display_text,
                    track.displayRadix,
                  );
                  const bubbleKey = analyzerBubbleKey(track.key, bubble);
                  const nextStartSample = track.isHla
                    ? bubbles[renderStartIndex + localIndex + 1]?.start_sample ??
                      nextFrame?.start_sample ??
                      null
                    : null;

                  let displayStyle: "flex" | "none";
                  let leftPx: number;
                  let widthPx: number;
                  let spanWidthPx: number | null = null;
                  let isSpilling = false;
                  let overflowLeft: boolean;
                  let overflowRight: boolean;
                  let text: string;
                  let initialTruncated = false;

                  if (track.isHla) {
                    const hlaLayout = hlaBubbleSpilloverLayout({
                      startSample: bubble.start_sample,
                      endSample: bubble.end_sample,
                      nextStartSample,
                      viewportStart,
                      viewportSamples: viewSamples,
                      viewportWidthPx: overlayWidth,
                      labels: formattedDisplayText,
                      multi,
                      resultCount: bubble.result_count,
                    });
                    displayStyle = hlaLayout.visible ? "flex" : "none";
                    leftPx = hlaLayout.leftPx;
                    widthPx = hlaLayout.visualWidthPx;
                    spanWidthPx = hlaLayout.spanWidthPx;
                    isSpilling = hlaLayout.isSpilling;
                    overflowLeft = hlaLayout.overflowLeft;
                    overflowRight = hlaLayout.overflowRight;
                    text = hlaLayout.inlineText;
                    initialTruncated = hlaLayout.isTruncated;
                  } else {
                    const left =
                      ((bubble.start_sample - viewportStart) / viewSamples) * overlayWidth;
                    const originalBubbleWidth =
                      ((bubble.end_sample - bubble.start_sample) / viewSamples) * overlayWidth;
                    const right = left + originalBubbleWidth;
                    const bubbleWidth = Math.max(
                      1,
                      Math.min(
                        originalBubbleWidth + Math.min(0, left),
                        overlayWidth - Math.max(left, 0),
                      ),
                    );
                    overflowLeft = left < 0;
                    overflowRight = right > overlayWidth;
                    const arrowWidth =
                      (overflowLeft ? BUBBLE_EDGE_ARROW_WIDTH_PX : 0) +
                      (overflowRight ? BUBBLE_EDGE_ARROW_WIDTH_PX : 0);
                    displayStyle = right >= 0 && left <= overlayWidth ? "flex" : "none";
                    leftPx = Math.max(left, 0);
                    widthPx = bubbleWidth;
                    text = multi
                      ? multiBubbleText(formattedDisplayText, bubble.result_count, bubbleWidth - 28)
                      : bestFrameText(formattedDisplayText, bubbleWidth - arrowWidth - 6);
                  }

                  const tooltip = multi
                    ? bubbleTooltipText(formattedDisplayText, bubble.result_count, multi, text)
                    : formattedDisplayText[0] ?? "";
                  const glitchHintLine =
                    !multi &&
                    i3cBubbleHasGlitchErrorText(
                      track.nativeDecoderKey || track.analyzerTypeKey,
                      tooltip,
                    )
                      ? analyzerT("i3cGlitchBubbleTip")
                      : "";
                  const pinnedHere = pinnedBubbleKey === bubbleKey;
                  const useRichPopover = shouldShowBubbleHoverCard({
                    isHla: track.isHla,
                    multi,
                    labels: formattedDisplayText,
                    renderedText: text,
                    isTruncated: initialTruncated,
                  });

                  const buildPopoverTarget = (): BubblePopoverTarget => ({
                    analyzerId: track.analyzerId,
                    analyzerName: track.analyzerName,
                    bubbleKey,
                    channel: track.role.channel,
                    color: track.color,
                    endSample: bubble.end_sample,
                    fallbackLabels: formattedDisplayText,
                    frameBegin: bubble.frame_id_interval.begin,
                    frameEnd: bubble.frame_id_interval.end,
                    glitchHintLine,
                    isHla: track.isHla,
                    multi,
                    resultCount: bubble.result_count,
                    severity: bubble.severity,
                    startSample: bubble.start_sample,
                    trackIndex,
                    trackKey: track.key,
                  });

                  function handleClick(event: MouseEvent<HTMLButtonElement>) {
                    event.stopPropagation();
                    cancelHoverPopover();
                    if (event.metaKey || event.ctrlKey) {
                      callbacksRef.current.onOpenTableFrame(track.analyzerId, firstFrameIndex);
                    } else {
                      callbacksRef.current.onSelectFrame(track.analyzerId, firstFrameIndex);
                      if (track.isHla) {
                        setPinnedPopover(buildPopoverTarget());
                      }
                    }
                  }

                  function handleMouseEnter() {
                    const liveText =
                      bubbleElementsRef.current.get(bubbleKey)?.textElement?.textContent ?? text;
                    const liveTruncated =
                      initialTruncated ||
                      (bubbleElementsRef.current.get(bubbleKey)?.textElement
                        ? bubbleElementsRef.current.get(bubbleKey)!.textElement!.scrollWidth >
                          bubbleElementsRef.current.get(bubbleKey)!.textElement!.clientWidth + 1
                        : false);
                    if (
                      shouldShowBubbleHoverCard({
                        isHla: track.isHla,
                        multi,
                        labels: formattedDisplayText,
                        renderedText: liveText,
                        isTruncated: liveTruncated,
                      })
                    ) {
                      scheduleHoverPopover(buildPopoverTarget());
                    }
                  }

                  const bubbleStyle: CSSProperties & Record<string, string | number> = {
                    display: displayStyle,
                    left: 0,
                    transform: `translate3d(${leftPx}px, 0, 0)`,
                    width: widthPx,
                    "--analyzer-color": track.color,
                  };
                  if (spanWidthPx !== null) {
                    bubbleStyle["--hla-span-width"] = `${spanWidthPx}px`;
                  }

                  return (
                    <button
                      className={`analyzerBubble ${track.isHla ? "hla" : ""} ${isSpilling ? "spilling" : ""} ${pinnedHere ? "pinned" : ""} ${multi ? "multi" : ""} ${highlighted ? "highlighted" : ""} ${overflowLeft ? "overflowLeft" : ""} ${overflowRight ? "overflowRight" : ""}`}
                      data-bubble-end={bubble.end_sample}
                      data-bubble-start={bubble.start_sample}
                      data-severity={track.isHla ? bubble.severity : undefined}
                      key={bubbleKey}
                      onClick={handleClick}
                      onDoubleClick={(event) => {
                        event.stopPropagation();
                        cancelHoverPopover();
                        callbacksRef.current.onZoomBubble(
                          track.analyzerId,
                          bubble.start_sample,
                          bubble.end_sample,
                          firstFrameIndex,
                        );
                      }}
                      onMouseEnter={handleMouseEnter}
                      onMouseLeave={() => cancelHoverPopover(bubbleKey)}
                      style={bubbleStyle}
                      ref={(element) => {
                        if (element) {
                          bubbleElementsRef.current.set(bubbleKey, {
                            endSample: bubble.end_sample,
                            element,
                            isHla: track.isHla,
                            labels: formattedDisplayText,
                            multi,
                            nextStartSample,
                            resultCount: bubble.result_count,
                            startSample: bubble.start_sample,
                            textElement: element.querySelector<HTMLElement>(".analyzerBubbleText"),
                          });
                        } else {
                          bubbleElementsRef.current.delete(bubbleKey);
                        }
                      }}
                      title={
                        useRichPopover
                          ? undefined
                          : `${tooltip}${glitchHintLine ? `\n${glitchHintLine}` : ""}\n${navigator.platform.includes("Mac") ? "⌘" : "Ctrl"}+click to scroll to table row`
                      }
                      type="button"
                    >
                      {track.isHla && <span className="analyzerBubbleHlaSpan" aria-hidden="true" />}
                      {!track.isHla && !multi && <span className="analyzerBubbleArrow left" />}
                      {multi && (
                        <span className="analyzerBubbleCounter">
                          {bubble.result_count > MAX_MULTI_BUBBLE_COUNT ? `${MAX_MULTI_BUBBLE_COUNT}+` : bubble.result_count}
                        </span>
                      )}
                      <span className="analyzerBubbleText">{text}</span>
                      {!track.isHla && !multi && <span className="analyzerBubbleArrow right" />}
                    </button>
                  );
                })}

                {hovered && previousIndex !== null && (
                  <AnalyzerBubbleNavigationButton
                    direction="previous"
                    onClick={() =>
                      callbacksRef.current.onGoToFrame(
                        track.analyzerId,
                        previousIndex,
                        previousFrame ?? undefined,
                      )
                    }
                  />
                )}
                {hovered && nextIndex !== null && (
                  <AnalyzerBubbleNavigationButton
                    direction="next"
                    onClick={() =>
                      callbacksRef.current.onGoToFrame(
                        track.analyzerId,
                        nextIndex,
                        nextFrame ?? undefined,
                      )
                    }
                  />
                )}
              </div>
            );
          });
        })}
      </>
    ),
    [
      analyzerT,
      bubbleTracksByChannel,
      bubbleDomViewport,
      cancelHoverPopover,
      hoveredTrackKey,
      pinnedBubbleKey,
      rowTops,
      scheduleHoverPopover,
      visibleChannelIndexes,
      // `viewportStart` / `viewportSamples` / `overlayWidth` are read above but
      // deliberately absent here. Listing them would rebuild every bubble
      // element on every frame of a gesture; the update effect rewrites position,
      // width and text imperatively, so the values captured at the last rebuild
      // are only a starting point. They are re-read whenever this memo does run,
      // which is what keeps a rebuild from flashing stale geometry.
    ],
  );

  const activePopover = pinnedPopover ?? hoverPopover;
  const activePopoverPinned = pinnedPopover !== null;
  const activePopoverAnalyzer = activePopover
    ? effectiveAnalyzers.find((item) => item.id === activePopover.analyzerId) ?? null
    : null;
  const activePopoverRowIndex = activePopover
    ? visibleChannelRows.get(activePopover.channel)
    : undefined;

  const activePopoverView = (() => {
    if (!activePopover || activePopoverRowIndex === undefined) return null;
    const anchorTopPx =
      (rowTops[activePopoverRowIndex] ?? 0) +
      activePopover.trackIndex * ANALYZER_STRIP_HEIGHT_PX +
      ANALYZER_BUBBLES_PADDING_PX;
    const baseAnchor = analyzerBubbleLayout(
      activePopover.startSample,
      activePopover.endSample,
      viewportStart,
      Math.max(1, viewportSamples),
      overlayWidth,
    );
    const position = computeBubblePopoverPosition({
      anchorLeftPx: baseAnchor.leftPx,
      anchorWidthPx: baseAnchor.widthPx,
      anchorTopPx,
      anchorHeightPx: ANALYZER_BUBBLES_HEIGHT_PX,
      overlayWidthPx: overlayWidth,
      overlayHeightPx: overlayHeight,
      pinned: activePopoverPinned,
    });

    const resolvedDetail = !activePopover.multi
      ? resolveAnalyzerFrameDetail({
          analyzers: effectiveAnalyzers,
          analyzerId: activePopover.analyzerId,
          frameIndex: activePopover.frameBegin,
        })
      : null;
    const singleLabel = resolvedDetail?.frame.label ?? activePopover.fallbackLabels[0] ?? "";
    const richDetail = resolvedDetail?.frame.rich_detail;
    const richMarkdown = richDetail?.markdown?.trim() ? richDetail.markdown : null;
    const richFields = richDetail?.fields ?? [];
    const activeSeverity =
      (!activePopover.multi ? richDetail?.severity : undefined) ?? activePopover.severity;
    const frameType = resolvedDetail?.frame.frame_type ?? "";
    const frameNumber = resolvedDetail?.frameNumber ?? activePopover.frameBegin + 1;
    const startSample = resolvedDetail?.frame.start_sample ?? activePopover.startSample;
    const endSample = resolvedDetail?.frame.end_sample ?? activePopover.endSample;
    const durationSamples = Math.max(0, endSample - startSample);
    const neighbors = !activePopover.multi
      ? analyzerFrameDetailNeighbors(activePopoverAnalyzer, activePopover.frameBegin)
      : { frameCount: 0, nextIndex: null, previousIndex: null };
    const multiItems: BubblePopoverItem[] = activePopover.multi
      ? resolveBubblePopoverItems({
          analyzer: activePopoverAnalyzer,
          frameBegin: activePopover.frameBegin,
          frameEnd: activePopover.frameEnd,
          fallbackLabels: activePopover.fallbackLabels,
          resultCount: activePopover.resultCount,
          maxItems: activePopoverPinned
            ? HLA_POPOVER_PINNED_MAX_ITEMS
            : HLA_POPOVER_HOVER_MAX_ITEMS,
        })
      : [];
    const remainingCount = activePopover.multi
      ? Math.max(0, activePopover.resultCount - multiItems.length)
      : 0;
    const copyText = activePopover.multi
      ? multiItems.map((item) => item.label).join("\n")
      : richMarkdown ?? singleLabel;
    const popoverCopyId = `${activePopover.bubbleKey}:${activePopover.frameBegin}:${activePopover.multi ? "m" : "s"}`;
    const copied = copiedPopoverKey === popoverCopyId;

    const validSampleRate =
      typeof sampleRateHz === "number" && Number.isFinite(sampleRateHz) && sampleRateHz > 0
        ? sampleRateHz
        : null;

    const stepToNeighbor = (neighborIndex: number) => {
      const neighborFrame = findAnalyzerDecodedFrame(
        activePopoverAnalyzer?.decodedFrames ?? [],
        neighborIndex,
      );
      callbacksRef.current.onGoToFrame(
        activePopover.analyzerId,
        neighborIndex,
        neighborFrame ?? undefined,
      );
      setPinnedPopover({
        ...activePopover,
        bubbleKey: `${activePopover.trackKey}:${neighborFrame?.start_sample ?? startSample}:${neighborIndex}:${neighborIndex + 1}`,
        endSample: neighborFrame?.end_sample ?? endSample,
        fallbackLabels: neighborFrame ? [neighborFrame.label] : [],
        frameBegin: neighborIndex,
        frameEnd: neighborIndex + 1,
        multi: false,
        parentCluster: null,
        resultCount: 1,
        severity: neighborFrame?.rich_detail?.severity,
        startSample: neighborFrame?.start_sample ?? startSample,
      });
    };

    const inspectClusterItem = (item: BubblePopoverItem) => {
      if (item.frameId === null) return;
      callbacksRef.current.onSelectFrame(activePopover.analyzerId, item.frameId);
      setPinnedPopover({
        ...activePopover,
        bubbleKey: `${activePopover.trackKey}:${item.startSample ?? startSample}:${item.frameId}:${item.frameId + 1}`,
        endSample: item.endSample ?? endSample,
        fallbackLabels: [item.label],
        frameBegin: item.frameId,
        frameEnd: item.frameId + 1,
        multi: false,
        parentCluster: activePopover,
        resultCount: 1,
        severity: item.severity,
        startSample: item.startSample ?? startSample,
      });
    };

    const handleCopyPopover = () => {
      if (!copyText) return;
      void navigator.clipboard
        ?.writeText(copyText)
        .then(() => {
          setCopiedPopoverKey(popoverCopyId);
          if (copiedTimerRef.current !== null) window.clearTimeout(copiedTimerRef.current);
          copiedTimerRef.current = window.setTimeout(() => {
            copiedTimerRef.current = null;
            setCopiedPopoverKey((current) => (current === popoverCopyId ? "" : current));
          }, 1200);
        })
        .catch(() => {
          setCopiedPopoverKey("");
        });
    };

    const popoverStyle: CSSProperties & Record<string, string | number> = {
      left: position.leftPx,
      width: position.widthPx,
      "--analyzer-color": activePopover.color,
      "--popover-caret-left": `${position.caretLeftPx}px`,
    };
    if (position.topPx !== null) popoverStyle.top = position.topPx;
    if (position.bottomPx !== null) popoverStyle.bottom = position.bottomPx;

    return (
      <div
        aria-label={activePopover.analyzerName}
        className={`analyzerHlaPopover ${activePopoverPinned ? "pinned" : "hover"} ${position.placement}`}
        data-analyzer-id={activePopover.analyzerId}
        data-mode={activePopoverPinned ? "pinned" : "hover"}
        data-severity={activeSeverity}
        onClick={activePopoverPinned ? (event) => event.stopPropagation() : undefined}
        onDoubleClick={activePopoverPinned ? (event) => event.stopPropagation() : undefined}
        onMouseDown={activePopoverPinned ? (event) => event.stopPropagation() : undefined}
        onPointerDown={activePopoverPinned ? (event) => event.stopPropagation() : undefined}
        onWheel={activePopoverPinned ? (event) => event.stopPropagation() : undefined}
        ref={activePopoverPinned ? popoverRef : undefined}
        role={activePopoverPinned ? "dialog" : "tooltip"}
        style={popoverStyle}
      >
        <span className="analyzerHlaPopoverCaret" aria-hidden="true" />
        <div className="analyzerHlaPopoverHeader">
          <span className="analyzerHlaPopoverDot" />
          <span className="analyzerHlaPopoverName" title={activePopover.analyzerName}>
            {activePopover.analyzerName}
          </span>
          {activePopover.multi ? (
            <span className="analyzerHlaPopoverBadge">
              {analyzerT("hlaMultiFramesBadge", { count: activePopover.resultCount })}
            </span>
          ) : (
            <span className="analyzerHlaPopoverNumber">#{frameNumber}</span>
          )}
          {activeSeverity ? (
            <span className={`analyzerSeverityChip severity-${activeSeverity}`}>
              {severityDisplayLabel(activeSeverity)}
            </span>
          ) : null}
          {!activePopover.multi && frameType ? (
            <span className="analyzerHlaPopoverType" title={frameType}>
              {frameType}
            </span>
          ) : null}
          {activePopoverPinned ? (
            <div className="analyzerHlaPopoverActions">
              {!activePopover.multi ? (
                <>
                  <button
                    aria-label={analyzerT("previousFrame")}
                    disabled={neighbors.previousIndex === null}
                    onClick={() => {
                      if (neighbors.previousIndex !== null) stepToNeighbor(neighbors.previousIndex);
                    }}
                    title={analyzerT("previousFrame")}
                    type="button"
                  >
                    <ChevronLeft size={13} />
                  </button>
                  <button
                    aria-label={analyzerT("nextFrame")}
                    disabled={neighbors.nextIndex === null}
                    onClick={() => {
                      if (neighbors.nextIndex !== null) stepToNeighbor(neighbors.nextIndex);
                    }}
                    title={analyzerT("nextFrame")}
                    type="button"
                  >
                    <ChevronRight size={13} />
                  </button>
                </>
              ) : null}
              <button
                aria-label={copied ? analyzerT("copied") : analyzerT("copyFrameText")}
                onClick={handleCopyPopover}
                title={copied ? analyzerT("copied") : analyzerT("copyFrameText")}
                type="button"
              >
                {copied ? <Check size={12} /> : <Copy size={12} />}
              </button>
              <button
                aria-label={analyzerT("zoomToFrame")}
                onClick={() =>
                  callbacksRef.current.onZoomBubble(
                    activePopover.analyzerId,
                    startSample,
                    endSample,
                    activePopover.frameBegin,
                  )
                }
                title={analyzerT("zoomToFrame")}
                type="button"
              >
                <Crosshair size={12} />
              </button>
              <button
                aria-label={analyzerT("openInTable")}
                onClick={() =>
                  callbacksRef.current.onOpenTableFrame(
                    activePopover.analyzerId,
                    activePopover.frameBegin,
                  )
                }
                title={analyzerT("openInTable")}
                type="button"
              >
                <Table2 size={12} />
              </button>
              <button
                aria-label={analyzerT("closePopover")}
                onClick={() => setPinnedPopover(null)}
                title={analyzerT("closePopover")}
                type="button"
              >
                <X size={12} />
              </button>
            </div>
          ) : null}
        </div>

        {activePopoverPinned && activePopover.parentCluster ? (
          <button
            className="analyzerHlaPopoverBack"
            onClick={() => setPinnedPopover(activePopover.parentCluster ?? null)}
            type="button"
          >
            <ArrowLeft size={11} />
            <span>
              {analyzerT("hlaBackToCluster", { count: activePopover.parentCluster.resultCount })}
            </span>
          </button>
        ) : null}

        {activePopoverPinned ? (
          <div className="analyzerHlaPopoverMeta">
            <span className="analyzerHlaPopoverMetaItem">
              <span className="analyzerHlaPopoverMetaLabel">{analyzerT("start")}</span>
              <span className="analyzerHlaPopoverMetaValue">
                {validSampleRate
                  ? formatAnalyzerFrameSeconds(startSample / validSampleRate)
                  : startSample.toLocaleString()}
              </span>
            </span>
            <span className="analyzerHlaPopoverMetaItem">
              <span className="analyzerHlaPopoverMetaLabel">{analyzerT("duration")}</span>
              <span className="analyzerHlaPopoverMetaValue">
                {validSampleRate
                  ? formatAnalyzerFrameSeconds(durationSamples / validSampleRate)
                  : analyzerT("samplesCount", { count: durationSamples.toLocaleString() })}
              </span>
            </span>
            {validSampleRate ? (
              <span className="analyzerHlaPopoverMetaItem">
                <span className="analyzerHlaPopoverMetaLabel">{analyzerT("startSample")}</span>
                <span className="analyzerHlaPopoverMetaValue">{startSample.toLocaleString()}</span>
              </span>
            ) : null}
          </div>
        ) : null}

        {activePopover.multi ? (
          <>
            <div className="analyzerHlaPopoverList">
              {multiItems.map((item, idx) => {
                const clickable = activePopoverPinned && item.frameId !== null;
                return clickable ? (
                  <button
                    className="analyzerHlaPopoverListItem interactive"
                    data-severity={item.severity}
                    key={`${item.frameId ?? idx}-${idx}`}
                    onClick={() => inspectClusterItem(item)}
                    type="button"
                  >
                    <span className="analyzerHlaPopoverListIndex">
                      #{item.frameId !== null ? item.frameId + 1 : idx + 1}
                    </span>
                    {item.severity ? (
                      <span className={`analyzerSeverityChip severity-${item.severity}`}>
                        {severityDisplayLabel(item.severity)}
                      </span>
                    ) : null}
                    {item.frameType ? (
                      <span className="analyzerHlaPopoverListType">{item.frameType}</span>
                    ) : null}
                    <span className="analyzerHlaPopoverListText">{item.label}</span>
                  </button>
                ) : (
                  <div
                    className="analyzerHlaPopoverListItem"
                    data-severity={item.severity}
                    key={`${item.frameId ?? idx}-${idx}`}
                  >
                    <span className="analyzerHlaPopoverListIndex">
                      #{item.frameId !== null ? item.frameId + 1 : idx + 1}
                    </span>
                    {item.severity ? (
                      <span className={`analyzerSeverityChip severity-${item.severity}`}>
                        {severityDisplayLabel(item.severity)}
                      </span>
                    ) : null}
                    {item.frameType ? (
                      <span className="analyzerHlaPopoverListType">{item.frameType}</span>
                    ) : null}
                    <span className="analyzerHlaPopoverListText">{item.label}</span>
                  </div>
                );
              })}
            </div>
            {remainingCount > 0 ? (
              <div className="analyzerHlaPopoverMore">
                {analyzerT("hlaMoreFrames", { count: remainingCount })}
              </div>
            ) : null}
          </>
        ) : (
          <>
            {richMarkdown ? (
              <div className="analyzerHlaPopoverBody rich">
                <SafeMarkdownView compact={!activePopoverPinned} markdown={richMarkdown} />
              </div>
            ) : (
              <div className="analyzerHlaPopoverBody">{singleLabel}</div>
            )}
            {activePopoverPinned && richFields.length > 0 ? (
              <AnalyzerStructuredFields defaultOpen={!richMarkdown} fields={richFields} />
            ) : null}
          </>
        )}

        {activePopover.glitchHintLine ? (
          <div className="analyzerHlaPopoverGlitchHint">{activePopover.glitchHintLine}</div>
        ) : null}

        {!activePopoverPinned ? (
          <div className="analyzerHlaPopoverFooter">
            {activePopover.isHla
              ? analyzerT("hlaPopoverHoverHint")
              : analyzerT("llaPopoverHoverHint")}
          </div>
        ) : activePopover.multi && multiItems.some((item) => item.frameId !== null) ? (
          <div className="analyzerHlaPopoverFooter">{analyzerT("hlaClickItemHint")}</div>
        ) : null}
      </div>
    );
  })();

  return (
    <div className="analyzerBubblesOverlay" ref={overlayRef}>
      <canvas className="analyzerMarkersCanvas" aria-hidden="true" />
      <div className="analyzerOverlayTransformLayer">{renderedContent}</div>
      {activePopoverView}
      {visibleGlitchBanner ? (
        <div
          className="analyzerGlitchHintBubble"
          data-analyzer-id={visibleGlitchBanner.analyzerId}
          role="status"
          onClick={(event) => event.stopPropagation()}
        >
          <AlertTriangle size={14} className="analyzerGlitchHintIcon" />
          <span className="analyzerGlitchHintText">
            {analyzerT("i3cGlitchOverlayBanner", {
              name: visibleGlitchBanner.analyzerName,
              count: visibleGlitchBanner.errorCount,
              suggestedScl: visibleGlitchBanner.suggestedSclNs,
            })}
          </span>
          {visibleGlitchBanner.firstErrorFrameIndex !== null ? (
            <button
              className="analyzerGlitchHintJump"
              onClick={() => {
                const frameRef: AnalyzerFrameRef | undefined =
                  visibleGlitchBanner.firstErrorStartSample !== null &&
                  visibleGlitchBanner.firstErrorEndSample !== null
                    ? {
                        frame_id: visibleGlitchBanner.firstErrorFrameIndex!,
                        start_sample: visibleGlitchBanner.firstErrorStartSample,
                        end_sample: visibleGlitchBanner.firstErrorEndSample,
                      }
                    : undefined;
                callbacksRef.current.onGoToFrame(
                  visibleGlitchBanner.analyzerId,
                  visibleGlitchBanner.firstErrorFrameIndex!,
                  frameRef,
                );
              }}
              type="button"
            >
              <Crosshair size={12} />
              <span>{analyzerT("jumpToFirstError")}</span>
            </button>
          ) : null}
          <button
            aria-label={analyzerT("dismissHint")}
            className="analyzerGlitchHintClose"
            onClick={() => setDismissedGlitchHintKey(visibleGlitchBanner.dismissKey)}
            title={analyzerT("dismissHint")}
            type="button"
          >
            <X size={12} />
          </button>
        </div>
      ) : null}
    </div>
  );
}

function visibleBubbleElementKeys(
  bubbleTracksByChannel: Map<number, AnalyzerBubbleTrack[]>,
  visibleChannelIndexes: number[],
  viewportStart: number,
  viewportSamples: number,
) {
  const tracks: AnalyzerBubbleKeyTrack[] = [];
  for (const channel of visibleChannelIndexes) {
    for (const track of bubbleTracksByChannel.get(channel) ?? []) {
      tracks.push({
        key: track.key,
        bubbles: track.window?.bubbles ?? [],
      });
    }
  }
  return visibleAnalyzerBubbleKeys(tracks, viewportStart, viewportSamples);
}

function multiBubbleTextFromValues(
  displayText: string[],
  resultCount: number,
  availableWidth: number,
) {
  return multiBubbleText(displayText, resultCount, availableWidth);
}

function drawAnalyzerMarker(
  context: CanvasRenderingContext2D,
  centerX: number,
  centerY: number,
  edgeType: "rising" | "falling",
) {
  const width = 9;
  const height = 6;
  const left = centerX - width / 2;
  const top = centerY - height / 2;
  context.beginPath();
  if (edgeType === "rising") {
    context.moveTo(left, top + height);
    context.lineTo(centerX, top);
    context.lineTo(left + width, top + height);
  } else {
    context.moveTo(left, top);
    context.lineTo(centerX, top + height);
    context.lineTo(left + width, top);
  }
  context.closePath();
  context.fill();
  context.stroke();
}


function snapProtocolMarkerToEdge(
  kind: import("../lib/api").AnalyzerProtocolMarker["kind"],
  sample: number,
  edgeSamples: number[],
) {
  if (
    edgeSamples.length === 0 ||
    !["one", "zero", "up_arrow", "down_arrow"].includes(kind)
  ) {
    return sample;
  }
  const nearest = nearestSortedSample(edgeSamples, sample);
  if (nearest === null) return sample;
  // These markers are emitted by the analyzer at a protocol sampling edge.
  // Keep them attached even when the sidecar's integer sample and the graph
  // tile differ by a few samples at very high zoom.
  return nearest;
}

function protocolMarkerEdgeSamples(
  analyzer: AnalyzerProtocolMarkerSource,
  kind: import("../lib/api").AnalyzerProtocolMarker["kind"],
  channel: WaveformTile["channels"][number] | undefined,
) {
  if (!channel) return [];
  if (
    (kind === "one" || kind === "zero") &&
    (analyzer.nativeDecoderKey === "swd" || analyzer.analyzerTypeKey === "swd")
  ) {
    return mergedEdgeSamples(channel);
  }
  if (kind === "up_arrow" || kind === "down_arrow") {
    const clockProtocol =
      analyzer.nativeDecoderKey === "spi" ||
      analyzer.nativeDecoderKey === "i2s" ||
      analyzer.nativeDecoderKey === "smbus" ||
      analyzer.nativeDecoderKey === "i3c" ||
      analyzer.nativeDecoderKey === "i2c" ||
      analyzer.analyzerTypeKey === "spi" ||
      analyzer.analyzerTypeKey === "i2s" ||
      analyzer.analyzerTypeKey === "smbus" ||
      analyzer.analyzerTypeKey === "i3c" ||
      analyzer.analyzerTypeKey === "i2c";
    if (!clockProtocol) return [];
    return kind === "up_arrow" ? channel.rising_edges : channel.falling_edges;
  }
  return [];
}

function protocolMarkerDrawOrder(
  kind: import("../lib/api").AnalyzerProtocolMarker["kind"],
): number {
  if (kind.startsWith("error_") || kind === "i3c_target_reset" || kind === "i3c_parity_error") {
    return 3;
  }
  if (
    kind === "i3c_ibi_ack" ||
    kind === "i3c_ibi_nack" ||
    kind === "i3c_hot_join" ||
    kind === "i3c_hdr_enter" ||
    kind === "i3c_hdr_restart" ||
    kind === "i3c_hdr_exit"
  ) {
    return 2;
  }
  if (kind === "start" || kind === "stop" || kind === "i3c_restart") {
    return 1;
  }
  return 0;
}

function mergedEdgeSamples(channel: WaveformTile["channels"][number]) {
  const cached = MERGED_EDGE_SAMPLE_CACHE.get(channel);
  if (cached) return cached;
  const merged = mergeSortedSamples(channel.rising_edges, channel.falling_edges);
  MERGED_EDGE_SAMPLE_CACHE.set(channel, merged);
  return merged;
}

function crispAnalyzerMarkerX(value: number) {
  return Math.round(value) + 0.5;
}


function analyzerMarkerEdgeType(analyzer: UiAnalyzerInstance): "rising" | "falling" {
  if (analyzer.type === "SPI") {
    return analyzer.spiClockPolarity === analyzer.spiClockPhase ? "rising" : "falling";
  }
  return "rising";
}

function useStableAnalyzerBubbleTracks(analyzers: UiAnalyzerInstance[]) {
  const cacheRef = useRef<AnalyzerBubbleTrack[] | null>(null);
  return useMemo(() => {
    const next = analyzers.flatMap((analyzer) => {
      const renderedTracksByRole = new Map(
        analyzer.renderedTracks.map((track) => [analyzerTrackRoleKey(track.channel, track.role), track]),
      );
      const analyzerTypeKey = analyzer.type.toLowerCase();
      return analyzerBubbleRoles(analyzer).map((role) => ({
        analyzerId: analyzer.id,
        analyzerName: analyzer.name,
        analyzerTypeKey,
        color: analyzer.color,
        displayRadix: analyzer.displayRadix,
        highlightedFrameIndex: analyzer.highlightedFrameIndex,
        isHla: isHlaAnalyzerTrack({
          hla: analyzer.hla,
          analyzerTypeKey,
          roleTitle: role.title,
        }),
        key: `${analyzer.id}:${role.title}:${role.channel}:bubbles`,
        nativeDecoderKey: analyzer.nativeDecoderId.toLowerCase(),
        role,
        window: renderedTracksByRole.get(analyzerTrackRoleKey(role.channel, role.title)) ?? null,
      }));
    });
    const cached = cacheRef.current;
    if (cached && analyzerBubbleTracksEqual(cached, next)) return cached;
    cacheRef.current = next;
    return next;
  }, [analyzers]);
}

function analyzerTrackRoleKey(channel: number, role: string) {
  return `${channel}\u0000${role}`;
}

function useStableAnalyzerMarkerTracks(analyzers: UiAnalyzerInstance[]) {
  const cacheRef = useRef<AnalyzerMarkerTrack[] | null>(null);
  return useMemo(() => {
    const next = analyzers.flatMap((analyzer) =>
      analyzerMarkerRoles(analyzer).map((role) => ({
        analyzerId: analyzer.id,
        edgeType: analyzerMarkerEdgeType(analyzer),
        key: `${analyzer.id}:${role.title}:${role.channel}:markers`,
        role,
      })),
    );
    const cached = cacheRef.current;
    if (cached && analyzerMarkerTracksEqual(cached, next)) return cached;
    cacheRef.current = next;
    return next;
  }, [analyzers]);
}

function useStableAnalyzerProtocolMarkerTracks(analyzers: UiAnalyzerInstance[]) {
  const cacheRef = useRef<AnalyzerProtocolMarkerTrack[] | null>(null);
  return useMemo(() => {
    const next = analyzers.flatMap((analyzer) =>
      analyzer.renderedTracks.flatMap((track) => {
        const markers = track.protocol_markers ?? [];
        if (markers.length === 0) return [];
        return [
          {
            analyzerId: analyzer.id,
            analyzerTypeKey: analyzer.type.toLowerCase(),
            channel: track.channel,
            markers,
            nativeDecoderKey: analyzer.nativeDecoderId.toLowerCase(),
          },
        ];
      }),
    );
    const cached = cacheRef.current;
    if (cached && analyzerProtocolMarkerTracksEqual(cached, next)) return cached;
    cacheRef.current = next;
    return next;
  }, [analyzers]);
}

function analyzerBubbleTracksEqual(left: AnalyzerBubbleTrack[], right: AnalyzerBubbleTrack[]) {
  if (left.length !== right.length) return false;
  return left.every((track, index) => {
    const candidate = right[index];
    return Boolean(
      candidate &&
        track.analyzerId === candidate.analyzerId &&
        track.analyzerName === candidate.analyzerName &&
        track.analyzerTypeKey === candidate.analyzerTypeKey &&
        track.color === candidate.color &&
        track.displayRadix === candidate.displayRadix &&
        track.highlightedFrameIndex === candidate.highlightedFrameIndex &&
        track.isHla === candidate.isHla &&
        track.key === candidate.key &&
        track.nativeDecoderKey === candidate.nativeDecoderKey &&
        track.window === candidate.window &&
        analyzerRolesEqual(track.role, candidate.role),
    );
  });
}

function analyzerMarkerTracksEqual(left: AnalyzerMarkerTrack[], right: AnalyzerMarkerTrack[]) {
  if (left.length !== right.length) return false;
  return left.every((track, index) => {
    const candidate = right[index];
    return Boolean(
      candidate &&
        track.analyzerId === candidate.analyzerId &&
        track.edgeType === candidate.edgeType &&
        track.key === candidate.key &&
        analyzerRolesEqual(track.role, candidate.role),
    );
  });
}

function analyzerProtocolMarkerTracksEqual(
  left: AnalyzerProtocolMarkerTrack[],
  right: AnalyzerProtocolMarkerTrack[],
) {
  if (left.length !== right.length) return false;
  return left.every((track, index) => {
    const candidate = right[index];
    return Boolean(
      candidate &&
        track.analyzerId === candidate.analyzerId &&
        track.analyzerTypeKey === candidate.analyzerTypeKey &&
        track.channel === candidate.channel &&
        track.markers === candidate.markers &&
        track.nativeDecoderKey === candidate.nativeDecoderKey,
    );
  });
}

function analyzerRolesEqual(left: AnalyzerChannelRole, right: AnalyzerChannelRole) {
  return (
    left.channel === right.channel &&
    left.hasBubbles === right.hasBubbles &&
    left.hasMarkers === right.hasMarkers &&
    left.title === right.title
  );
}

function AnalyzerBubbleNavigationButton({
  direction,
  onClick,
}: {
  direction: "previous" | "next";
  onClick: () => void;
}) {
  const shortcut = navigator.platform.includes("Mac") ? "⌘" : "Ctrl";
  return (
    <button
      aria-label={`${direction === "next" ? "Next" : "Previous"} Data`}
      className={`analyzerBubbleNavigationButton ${direction}`}
      onClick={(event) => {
        event.stopPropagation();
        onClick();
      }}
      onDoubleClick={(event) => event.stopPropagation()}
      type="button"
    >
      {direction === "next" ? <NextBubbleIcon /> : <PreviousBubbleIcon />}
      <span className={`analyzerBubbleNavigationTooltip ${direction}`}>
        <span>{direction === "next" ? "Next Data" : "Previous Data"}</span>
        <span className="shortcutIcon">
          <span className="shortcutPiece">{shortcut}</span>
          <span className="shortcutPiece">{direction === "next" ? "→" : "←"}</span>
        </span>
      </span>
    </button>
  );
}

function bestFrameText(displayText: string[], widthPx: number) {
  let best = "";
  let bestLength = -1;
  let shortest = "";
  let shortestLength = Number.POSITIVE_INFINITY;
  const visit = (candidate: string) => {
    const length = candidate.length;
    if (length * APPROXIMATE_CHARACTER_WIDTH_PX < widthPx && length > bestLength) {
      best = candidate;
      bestLength = length;
    }
    if (length <= shortestLength) {
      shortest = candidate;
      shortestLength = length;
    }
  };
  for (const label of displayText) visitFrameTextCandidates(label, visit);
  return best || shortest;
}

function bestSingleFrameText(label: string, widthPx: number) {
  let best = "";
  let bestLength = -1;
  let shortest = "";
  let shortestLength = Number.POSITIVE_INFINITY;
  visitFrameTextCandidates(label, (candidate) => {
    const length = candidate.length;
    if (length * APPROXIMATE_CHARACTER_WIDTH_PX < widthPx && length > bestLength) {
      best = candidate;
      bestLength = length;
    }
    if (length <= shortestLength) {
      shortest = candidate;
      shortestLength = length;
    }
  });
  return best || shortest;
}

function visitFrameTextCandidates(label: string, visit: (candidate: string) => void) {
  const quoted = label.match(QUOTED_HEX_LABEL_PATTERN);
  visit(label);
  if (quoted) {
    visit(quoted[1]);
    visit(quoted[2]);
  }
}

function multiBubbleText(
  displayText: string[],
  resultCount: number,
  widthPx: number,
) {
  let text = "";
  displayText.forEach((label, index) => {
    if (index > 0) text += "·";
    text += bestSingleFrameText(label, widthPx);
  });
  const suffix = displayText.length < resultCount ? "..." : "";
  const output = `${text}${suffix}`;
  return output.length > MAX_MULTI_BUBBLE_TEXT_LENGTH
    ? `${output.slice(0, MAX_MULTI_BUBBLE_TEXT_LENGTH)}...`
    : output;
}

function bubbleTooltipText(
  displayText: string[],
  resultCount: number,
  multi: boolean,
  bubbleText: string,
) {
  const text = displayText.join("·");
  const output = text || bubbleText;
  const clipped = output.length > 80 ? `${output.slice(0, 80)}...` : output;
  if (multi || resultCount > 1) {
    return `[${resultCount} results] ${clipped}`;
  }
  return clipped;
}

function formattedBubbleDisplayText(
  displayText: string[],
  displayRadix: UiAnalyzerInstance["displayRadix"],
) {
  if (displayText.length === 0) return EMPTY_FORMATTED_BUBBLE_TEXT;
  let cachedByRadix = FORMATTED_BUBBLE_TEXT_CACHE.get(displayText);
  if (!cachedByRadix) {
    cachedByRadix = new Map();
    FORMATTED_BUBBLE_TEXT_CACHE.set(displayText, cachedByRadix);
  }
  const cached = cachedByRadix.get(displayRadix);
  if (cached) return cached;
  const formatted = displayText.map((label) => formatAnalyzerText(label, displayRadix));
  cachedByRadix.set(displayRadix, formatted);
  return formatted;
}

function NextBubbleIcon() {
  return (
    <svg aria-hidden="true" height="11" viewBox="0 0 18 11" width="18">
      <path d="M9.024 5.867 8.997 6.31l.436.08 2.719.496-.023.126-3.268-.598-.065-.011.012-.065.262-3.36.128.023-.174 2.866Z" fill="currentColor" stroke="currentColor" />
      <path d="M16.708 7.118c-2.622-5.209-4.118-5.32-7.532-.979" fill="none" stroke="currentColor" strokeWidth="1.5" />
      <path d="M1.01 1.981h4.846L7 4.981l-1.144 3H1.01L0 4.981l1.01-3Z" fill="currentColor" />
    </svg>
  );
}

function PreviousBubbleIcon() {
  return (
    <svg aria-hidden="true" height="11" viewBox="0 0 18 11" width="18">
      <path d="m8.879 5.867.027.443-.436.08-2.718.496.023.126 3.267-.598.065-.011-.012-.065-.262-3.36-.128.023.174 2.866Z" fill="currentColor" stroke="currentColor" />
      <path d="M1.196 7.118c2.621-5.209 4.117-5.32 7.532-.979" fill="none" stroke="currentColor" strokeWidth="1.5" />
      <path d="M17.123 2.662a.998.998 0 0 0-.948-.681h-3.438a1 1 0 0 0-.935.643l-.763 2a1 1 0 0 0 0 .713l.763 2a1 1 0 0 0 .935.644h3.438a.998.998 0 0 0 .948-.681l.673-2a1 1 0 0 0 0-.638l-.673-2Z" fill="currentColor" />
    </svg>
  );
}
