import { maxDigitalChannelsForCapabilities as maxChannelsForCapabilities } from "./lib/deviceCapabilities";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import {
  ArrowRightLeft,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Copy,
  Clock3,
  FileDown,
  FolderOpen,
  Globe,
  GripVertical,
  Maximize2,
  MoreVertical,
  Minus,
  Pencil,
  PlugZap,
  Plus,
  RefreshCw,
  Languages,
  LogOut,
  Save,
  Search,
  Settings2,
  SlidersHorizontal,
  Table2,
  Terminal,
  Trash2,
  Unplug,
  Usb,
  Users,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import {
  CSSProperties,
  Fragment,
  KeyboardEvent as ReactKeyboardEvent,
  MouseEvent as ReactMouseEvent,
  PointerEvent as ReactPointerEvent,
  ReactNode,
  RefObject,
  UIEvent as ReactUIEvent,
  WheelEvent as ReactWheelEvent,
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import type { TFunction } from "i18next";
import i18n from "./i18n";
import { useTranslation } from "react-i18next";
import {
  DragDropContext,
  Draggable,
  DraggableProvidedDragHandleProps,
  DropResult,
  Droppable,
  DroppableProps,
} from "react-beautiful-dnd";
import advancedIcon from "./assets/saleae/sidebar/advanced.svg";
import analyzersIcon from "./assets/saleae/sidebar/analyzers.svg";
import cursorsIcon from "./assets/saleae/sidebar/cursors.svg";
import devicesIcon from "./assets/saleae/sidebar/devices.svg";
import extensionsIcon from "./assets/saleae/sidebar/extensions.svg";
import mcpIcon from "./assets/saleae/sidebar/mcp.svg";
import { McpSettingsPanel } from "./components/McpSettingsPanel";
import { RemoteSettingsPanel } from "./components/RemoteSettingsPanel";
import type { ConnectedDesktopRemoteSummary } from "./components/RemoteConnectForm";
import remoteIcon from "./assets/saleae/sidebar/remote.svg";
import { FloatingTerminal } from "./components/FloatingTerminal";
import measurementsIcon from "./assets/saleae/sidebar/measurements.svg";
import notesIcon from "./assets/saleae/sidebar/notes.svg";
import recordingSettingsIcon from "./assets/saleae/sidebar/recordingSettings.svg";
import timingMarkersIcon from "./assets/saleae/sidebar/timingMarkers.svg";
import triggerFallingIcon from "./assets/saleae/trigger/falling.svg";
import triggerPulseHighIcon from "./assets/saleae/trigger/pulse-high.svg";
import triggerPulseLowIcon from "./assets/saleae/trigger/pulse-low.svg";
import triggerRisingIcon from "./assets/saleae/trigger/rising.svg";
import emptyMeasurementArt from "./assets/saleae/empty_measurement.svg";
import { AdvancedOptionsPanel } from "./components/AdvancedOptionsPanel";
import { applyWorkbenchAnnotations, applyWorkbenchResult, readWorkbenchSnapshot, sameCapture, waveformAnnotationFromWorkbench, waveformAnnotationInput, timingMarkersFromWorkbench, timingMarkerOperations, undoWorkbenchAnnotations, workbenchEditToken, type AnnotationResult, type WorkbenchEvent, type WorkbenchSnapshot, type AnnotationOperation } from "./lib/workbench";
import { replaceWorkbenchAnalyzers, readChannelLayout, reportChannelLayout, type CaptureRef, type ChannelLayoutCommand, type ChannelLayout } from "./lib/workbench";
import { analyzerMetadataList, analyzersFromWorkbench, commitWorkbenchAnalyzers, mergeAnalyzerSnapshot, sameAnalyzerSettings } from "./lib/workbenchAnalyzers";
import { CaptureNotesPanel } from "./components/CaptureNotesPanel";
import { AnalyzerBubblesOverlay } from "./components/AnalyzerBubblesOverlay";
import { AnalyzerSettingsDialog } from "./components/AnalyzerSettingsDialog";
import {
  AnalyzerResultHeader,
  AnalyzerResultRow,
  analyzerResultTableLayout,
  formatAnalyzerChannelValue,
  formatAnalyzerTableRoleValue,
} from "./components/AnalyzerResultTable";
import { AnalyzerFrameDetail } from "./components/AnalyzerFrameDetail";
import { HlaSettingsDialog } from "./components/HlaSettingsDialog";
import { reconcileHlaAnalyzers } from "./lib/analyzers";
import { cancelHlaDecodes } from "./lib/api";
import { DeviceStartScreen } from "./components/DeviceStartScreen";
import { CaptureSaveDialog } from "./components/CaptureSaveDialog";
import { CaptureConvertDialog } from "./components/CaptureConvertDialog";
import {
  captureExtensionFromPath,
  companionPathFor,
  defaultSavePathFor,
  fileNameFromPath,
  normalizeSaveOutputPath,
  OPEN_CAPTURE_EXTENSIONS,
  type CompatibleExportFormat,
} from "./lib/captureFormats";
import { ExtensionsPanel } from "./components/ExtensionsPanel";
import { LogicToolbar } from "./components/LogicToolbar";
import { DigitalChannelLabel, SaleaeSidebarIcon, WorkbenchRailButton, WorkbenchWindowBar } from "./components/WorkbenchChrome";
import { ThemeSettings } from "./components/ThemeSettings";
import { PreferencesDialog } from "./components/PreferencesDialog";
import type { ThemePreview } from "./components/CustomThemeEditor";
import { loadThemeLibrary, saveThemeLibrary, themeChannelProfile, type ThemeChannelContext, type ThemeLibrary } from "./lib/customThemes";
import { SaleaeIcon } from "./components/SaleaeIcon";
import { AnalyzerLibraryMenu } from "./components/AnalyzerLibraryMenu";
import type { AnalyzerLibraryChoice } from "./components/AnalyzerLibraryMenu";
import { AnalogWaveformOverlay } from "./components/AnalogWaveformOverlay";
import { StripChartScrollbar } from "./components/StripChartScrollbar";
import { TimingDisplayCanvas } from "./components/TimingDisplayCanvas";
import {
  TimingMarkersOverlay,
  TimingMarkersPanel,
} from "./components/timingMarkers/TimingMarkers";
import { WaveformCanvas } from "./components/WaveformCanvas";
import { WaveformAnnotationEditor } from "./components/WaveformAnnotationEditor";
import { RangeAnnotationsOverlay } from "./components/RangeAnnotationsOverlay";
import { WaveformAnnotationsOverlay } from "./components/WaveformAnnotationsOverlay";
import {
  WAVEFORM_ANNOTATION_COLORS,
  WAVEFORM_ANNOTATION_NOTE_LIMIT,
  WAVEFORM_ANNOTATION_TITLE_LIMIT,
  clampWaveformAnnotationSample,
  normalizeWaveformAnnotations,
  trimWaveformAnnotations,
} from "./lib/waveformAnnotations";
import { resolveWaveformPointerSample } from "./lib/waveformEdgeSnap";
import { graphTileCanServeViewport } from "./lib/waveformTileCoverage";
import { virtualListWindow } from "./lib/virtualList";
import { AnalyzerTableRequestQueue, visitAnalyzerTablePages } from "./lib/analyzerTableRequests";
import type { AnalyzerFrameTableWindow } from "./lib/api";
import { defaultCaptureViewportSamples, previewCaptureViewportSamples } from "./lib/liveViewport";
import {
  maximumCaptureViewportSamples,
  maximumDataViewportSamples,
  minimumViewportSamples,
  normalizeCaptureViewport,
  normalizeLiveCaptureViewport,
} from "./lib/captureViewport";
import {
  analyzerRenderRequestIntervalMs,
  analyzerRenderedTracksMatchRequests,
  analyzerRenderViewportCanServe,
  nextAnalyzerRenderProgress,
  preserveLiveAnalyzerTracks,
} from "./lib/analyzerRenderScheduling";
import { traceAnalyzerPerformance } from "./lib/analyzerPerformance";
import {
  dispatchSessionViewIntent,
  ensureSessionFrameLoop,
  hasSessionFrameLoop,
  invalidateSessionFrame,
  readFrameHealth,
  readFrameState,
  releaseSessionFrameLoop,
  setSessionFrameLive,
  subscribeFrameHealth,
} from "./lib/frameStore";
import { useSessionFrameState } from "./lib/useFrameState";
import { setZoomAnimationDurationScale, zoomAnimationDurationMs } from "./lib/wheelZoom";
import {
  analyzerCanRenderTracksLocally,
  analyzerTrackRequestsForAnalyzer,
  buildLocalAnalyzerTrackWindow,
  reuseAnalyzerTrackWindows,
} from "./lib/analyzerTrackWindows";
import {
  analyzerFrameListChannelRoles,
  analyzerFrameListRowsForWindow,
  analyzerFrameListRowsFromRefs,
  analyzerFrameListSources,
  countAnalyzerFrameRows,
  filterAnalyzerFrameListRefs,
  findAnalyzerFrameById,
  findAnalyzerFrameRefPosition,
  findAnalyzerFrameRowPosition,
  forEachAnalyzerFrameListRow,
  type AnalyzerFrameListRef,
  type AnalyzerFrameListRow,
} from "./lib/analyzerFrameList";
import {
  analyzerFrameDetailKey,
  analyzerFrameDetailNeighbors,
  resolveAnalyzerFrameDetail,
  type AnalyzerFrameDetail as AnalyzerFrameDetailData,
} from "./lib/analyzerFrameDetail";
import {
	  cancelCapture,
	  AnalyzerFrameRef,
	  AnalyzerTrackWindow,
  CaptureMemoryUsage,
  CaptureProgress,
  CaptureSettings,
  CaptureSummary,
  CaptureTriggerKind,
  CaptureTriggerMetadata,
		  configurePwm,
		  decodeAnalyzerFrameBatch,
		  decodeSaleaeAnalyzerBackgroundStep,
  decodeAnalyzerFrameTableSearchWindow,
  decodeAnalyzerFrameTableWindow,
  decodeAnalyzerFrames,
  DecodedFrame,
  DecoderBackendKind,
  deviceCapabilities,
  DeviceInfo,
  discoverLocalHlaExtensions,
  validateLocalExtensionPaths,
  applyBackendLogLevels,
  clearLogs,
  copyLogFiles,
  exportLogs,
  readDiagnostics,
  readLogStatus,
  setLogPaused,
  type LogStatus,
  DigitalRangeMeasurementStats,
  DiagnosticEvent,
  ExternalTriggerMode,
  exportCapture,
  HardwareCaptureCapabilities,
  HardwareChannelModeInfo,
  isTauriRuntime,
  isWebUsbRuntime,
  listDevices,
  measureDigitalRange,
  nearestDigitalTransition,
  openCapture,
  OpenCaptureResult,
  prepareDevice,
  requestWebUsbDevice,
  releaseGraphSession,
  renderGraphFrame,
  saveCapture,
  saleaeDecoderCatalog,
  setGraphViewLimits,
  SigrokDecoderCatalog,
  sigrokDecoderCatalog,
  SigrokDecoderCatalogItem,
  startCapture,
  syncLinuxSelectTheme,
  trimCapture,
  ViewIntent,
  writeTextFile,
  WaveformAnnotation,
  WaveformTile,
} from "./lib/api";
import { formatBytes, formatRate, formatSamples, formatSeconds, trimNumber } from "./lib/format";
import { remoteId } from "./lib/remote";
import {
  copyBrowserText,
  currentRemoteRuntime,
  hasWorkbenchRuntime,
  parseRemoteDeviceKey,
  parseRemoteSessionKey,
  pickBrowserCapture,
  RemoteCaptureCancelled,
  remoteRuntimeForSession,
  remoteSessionKey,
  saveBrowserFile,
  setActiveDesktopRemoteRuntime,
  type RemoteRuntime,
} from "./lib/remoteRuntime";
import { applyCapturePresentation, capturePresentation, presentationKey, writeCapturePresentation, type CapturePresentation } from "./lib/presentation";
import { ProtocolTriggerPanel } from "./components/ProtocolTriggerPanel";
import { mcpCaptureAnalyzers, type McpCaptureStartedEvent, type McpCaptureFinishedEvent } from "./lib/mcpCapture";
import {
  buildProtocolTrigger, defaultProtocolTrigger, ProtocolTriggerValidationError,
  type ProtocolTriggerConfig, type UiAnalyzerTriggerState,
} from "./lib/protocolTrigger";
import { formatLogEntries, logSnapshot, setLogLevel, setLogModuleLevels, setPaused } from "./lib/logger";
import {
  ChannelDeleteDataMode,
  ChannelTrimPreview,
  isChannelDeleteDataVisible,
  resolveChannelTrimRange,
} from "./lib/channelContextMenu";
import {
  ANALYZER_CATALOG_GROUPS,
  AnalyzerDisplayRadix,
  analyzerCanRunDecoder,
  analyzerCatalogChoiceKey,
  analyzerChoiceForCommandKey,
  analyzerChannelIndexes,
  analyzerChannelRoleLabel,
  analyzerChannelRoles,
  analyzerDecodeSettings,
  analyzerDecodeSignature as getAnalyzerDecodeSignature,
  analyzerHasLazyNativeFramePlaceholder,
  analyzerUsesLazyNativeSummary,
  decoderBackendLabel,
  DISPLAY_RADIX_OPTIONS,
  formatAnalyzerText,
  analyzerStripInsetForChannel,
  createAnalyzerInstanceFromSigrokCatalog,
  createAnalyzerInstanceFromSaleaeCatalog,
  lazyNativeAnalyzerFrameCount,
  mergeAnalyzerTrackFrames,
  normalizeDecodedFrameOrder,
  normalizeAnalyzerDisplayRadix,
  SALEAE_ANALYZER_COLORS,
  createAnalyzerInstance,
  restoreSaleaeAnalyzer,
  saleaeAnalyzerMetadata,
  sigrokCatalogDetailName,
  sigrokCatalogDisplayName,
  UiAnalyzerInstance,
} from "./lib/analyzers";
import {
  SALEAE_DEFAULT_DIGITAL_ROW_HEIGHT_PX,
  SALEAE_DIGITAL_ROW_AUTOSIZE_MAX_PX,
  SALEAE_DIGITAL_ROW_AUTOSIZE_MAX_PERCENT,
  fitChannelRowsToViewport,
  fitSaleaeDigitalRowsToViewport,
  makeSaleaeDigitalRowHeights,
  saleaeChannelContentHeight,
  saleaeChannelResizeHandleTop,
  SALEAE_DIGITAL_ROW_V2_MIN_HEIGHT_PX,
  SALEAE_ROW_V2_SPACING_PX,
} from "./lib/saleaeChannelLayout";
import { saleaeLegacyChannelColor } from "./lib/saleaeChannelColors";
import {
  ANALOG_ROW_MIN_HEIGHT_PX,
  analogChannelCountForCapabilities,
  analogChannelsForCapabilities,
  analogSampleRateOptionsForCapabilities,
  ANALOG_VIEW_RANGE_MIN_VOLTS,
  cloneAnalogChannels,
  enabledAnalogChannels,
  UiAnalogChannelSettings,
} from "./lib/analogChannels";
import {
  extensionAnalyzerChoices,
  extensionRecordFromPackage,
  loadUiExtensions,
  mergeDiscoveredLocalExtensions,
  reconcileLocalExtensionPaths,
  saveUiExtensions,
  UiExtensionRecord,
} from "./lib/extensions";
import {
  AnalyzerCommands,
  CommandPayload,
  MarkerCommands,
  MeasurementCommands,
  SIDEBAR_COMMAND_TO_PANEL,
  SIDEBAR_PANELS,
  SIDEBAR_PANEL_SHORTCUTS,
  SIDEBAR_SHORTCUT_TO_COMMAND,
  SidebarCommands,
  SidebarPanel,
  UiCommand,
} from "./lib/sidebar";
import {
  findSaleaeGraphChannelIndexAtY,
  getSaleaeGraphChannelLayout,
} from "./lib/saleaeGraphLayout";
import {
  loadScreenshotSettings,
  persistScreenshotSettings,
  ScreenshotCaptureRect,
  ScreenshotDestination,
  takeScreenshot,
} from "./lib/screenshots";
import {
  captureNameFromSavedPath,
  AppLocale,
  DEFAULT_UI_PREFERENCES,
  loadUiPreferences,
  persistUiPreferences,
  SUPPORTED_LOCALES,
  UiPreferences,
} from "./lib/preferences";
import {
  copyRangeMeasurementValues,
  DEFAULT_DIGITAL_RANGE_MEASUREMENTS,
  DIGITAL_RANGE_MEASUREMENT_CATEGORIES,
  DigitalRangeMeasurementId,
  ensureRangeMeasurementIds,
  formatDeltaTime,
  formatRangeMeasurementValue,
  rangeMeasurementDefinition,
} from "./lib/rangeMeasurements";
import {
  getDefaultTimingMarkerColor,
  getNextTimingMarkerNumber,
  normalizeTimingMarker,
  TimingMarkerKind,
  UiTimingMarker,
  UiTimingMarkerPlacement,
} from "./lib/timingMarkers";
import {
  applyUiTheme,
  getUiTheme,
  setActiveUiTheme,
  unregisterUiTheme,
} from "./lib/themes";
type FooterPopover = "devices" | "newSession" | "zoom" | "language" | null;

const GRAPH_MIN_WIDTH = 50;
const GRAPH_ROW_LABEL_MAX_WIDTH = 293;
const SIDEBAR_DEFAULT_WIDTH = 300;
const SIDEBAR_MIN_WIDTH = 300;
const SIDEBAR_TABS_CHANGER_WIDTH = 47;
/** How often the advanced panel re-reads the backend log status. Long enough
 *  not to chatter, short enough that a rotation is visible without a restart. */
const LOG_STATUS_POLL_MS = 5_000;
/** Text is the secondary path, so it stays small enough to actually paste. */
const LOG_TEXT_BYTES = 64 * 1024;

// Routes the waveform through the backend-owned frame loop instead of the
// frontend's tile pipeline (level-of-detail bands, request rate limits, raster
// caches and the fallback chain). Flipping this to `true` is the whole switch:
// the old path stays intact underneath until the new one has been validated on
// real captures.
const useBackendFrameLoop = () => !isWebUsbRuntime();

interface WaveformAnnotationEditorState {
  annotation: WaveformAnnotation;
  isNew: boolean;
  snapshot: WorkbenchSnapshot | null;
}

let waveformAnnotationSequence = 0;

/** Ids only need to be unique inside the session that owns the annotation. */
function nextWaveformAnnotationId() {
  waveformAnnotationSequence += 1;
  return `annotation-${Date.now().toString(36)}-${waveformAnnotationSequence}`;
}

export interface UiSession {
  id: string;
  name: string;
  sourcePath?: string | null;
  readOnly: boolean;
  selectedDevice: string;
  settings: CaptureSettings;
  deviceSettings: UiDeviceSettings;
  channelOrder: number[];
  channelLabels: string[];
  channelHeights: number[];
  hiddenDigitalChannels: boolean[];
  manualChannelLayout: boolean;
  channelLayoutCommand?: { capture: CaptureRef; command: ChannelLayoutCommand; applied: boolean };
  showInteractiveMeasurement: boolean;
  graphScrollTop: number;
  summary: CaptureSummary | null;
  progress: CaptureProgress | null;
  memoryUsage: CaptureMemoryUsage | null;
  tile: WaveformTile | null;
  cursorState: UiCursorState;
  canvasWidth: number;
  viewportStart: number;
  viewportSamples: number;
  viewportMaxSamples: number | null;
  liveViewportMode: "auto" | "manual";
  diagnostics: DiagnosticEvent[];
  busy: boolean;
  message: string;
  analyzers: UiAnalyzerInstance[];
  analyzerDataPane: "table" | "terminal";
  analyzerTrigger: UiAnalyzerTriggerState;
  rangePlacement: UiRangePlacement | null;
  rangeMeasurements: UiRangeMeasurement[];
  timingMarkerPlacement: UiTimingMarkerPlacement | null;
  timingMarkers: UiTimingMarker[];
  notes: string;
  selectedAnnotationId: string | null;
  waveformAnnotations: WaveformAnnotation[];
  workbenchSnapshot: WorkbenchSnapshot | null;
  annotationEditor: WaveformAnnotationEditorState | null;
}

interface PendingCaptureUiUpdate {
  progress?: CaptureProgress;
  memoryUsage?: CaptureMemoryUsage;
  summary?: CaptureSummary;
}

interface CaptureUpdatedEvent {
  session_id: string;
  summary: CaptureSummary;
}

interface CaptureMemoryUpdatedEvent {
  session_id: string;
  usage: CaptureMemoryUsage;
}

interface CaptureTriggeredEvent {
  session_id: string;
  trigger: CaptureTriggerMetadata;
}

interface AnalyzerEditState {
  analyzer: UiAnalyzerInstance;
  isNew: boolean;
  sessionId: string;
  workbenchSnapshot?: WorkbenchSnapshot | null;
}

type UiRecordingMode = "FreeRun" | "Timer" | "Trigger";
type UiTriggerEdge = "Rising Edge" | "Falling Edge" | "High Pulse" | "Low Pulse";
type UiTriggerCondition = "Ignore" | "Low" | "High";

interface UiDeviceSettings {
  analogChannels: UiAnalogChannelSettings[];
  analogSampleRateHz: number;
  bufferSizeMb: number;
  captureMode: UiRecordingMode;
  clockNegedge: boolean;
  digitalChannels: boolean[];
  externalTriggerMode: ExternalTriggerMode;
  glitchFilterEnabled: boolean;
  pwmDutyPercent: number;
  pwmEffectiveDutyPercent: number | null;
  pwmEffectiveFrequencyHz: number | null;
  pwmEnabled: boolean;
  pwmFrequencyHz: number;
  singleShotEnabled: boolean;
  singleShotHighResolution: boolean;
  singleShotPostTriggerMs: number;
  singleShotPreTriggerMs: number;
  triggerHoldoffMs: number;
  triggerOutEnabled: boolean;
  triggerChannel: number;
  triggerConditions: UiTriggerCondition[];
  triggerEdge: UiTriggerEdge;
  triggerSamplingEnabled: boolean;
  triggerSamplingPriority: "Sample Rate" | "Duration";
  triggerSamplingRateHz: number;
  triggerPulseWidthUs: number;
  trimAfterCapture: boolean;
}

interface UiCursorState {
  visible: boolean;
  x1Sample: number;
  x2Sample: number;
  y1Channel: number;
  y2Channel: number;
}

interface UiRangeMeasurement {
  annotationsVisible: boolean;
  channelIndex: number;
  color: string;
  endSample: number;
  expanded: boolean;
  id: string;
  measurementError: string | null;
  measurements: DigitalRangeMeasurementId[];
  measurementStats: DigitalRangeMeasurementStats | null;
  measurementStatsBusy: boolean;
  measurementStatsKey: string | null;
  name: string;
  note: string;
  selected: boolean;
  showTooltip: boolean;
  startSample: number;
  tooltipPosition: { x: number; y: number } | null;
}

interface UiRangePlacement {
  channelIndex: number | null;
  currentSample: number | null;
  startedBy: "command" | "selectionKey";
  startSample: number | null;
}

type ChannelContextMenuSource = "label" | "graph";

interface ChannelContextMenuState {
  channelIndex: number;
  sample?: number;
  source: ChannelContextMenuSource;
  x: number;
  y: number;
}

interface PendingChannelTrim {
  mode: ChannelDeleteDataMode;
  range: ChannelTrimPreview;
  sessionId: string;
}

interface ScreenshotNotificationAction {
  label: string;
  onClick: () => void;
  primary?: boolean;
}

interface ScreenshotNotification {
  actions?: ScreenshotNotificationAction[];
  body: string;
  heading: string;
  id: number;
  type: "error" | "success";
}

const ANALYZER_FRAME_ROW_SEARCH_TEXT_CACHE = new WeakMap<DecodedFrame, Map<string, string>>();

const DEFAULT_DEVICE_ID = "fake:sigpilot-demo";
const DEFAULT_BUFFER_SIZE_MB = 1024;
const DEFAULT_DEMO_BUFFER_SIZE_MB = 4096;
const SCREENSHOT_CONTEXT_MENU_CLOSE_DELAY_MS = 300;
const SCREENSHOT_WINDOW_CONTEXT_MENU_CLOSE_DELAY_MS = 100;
const SCREENSHOT_FEEDBACK_VISIBLE_MS = 520;
const SCREENSHOT_NOTIFICATION_VISIBLE_MS = 4_000;
const ANALYZER_TABLE_HEADER_HEIGHT_PX = 28;
const ANALYZER_TABLE_ROW_HEIGHT_PX = 28;
const ANALYZER_TERMINAL_ROW_HEIGHT_PX = 18;
const ANALYZER_LIST_OVERSCAN_ROWS = 12;
const ANALYZER_RENDERED_FRAME_CACHE_LIMIT = 5_000;
const FALLBACK_SAMPLE_RATES = [
  2_000,
  5_000,
  10_000,
  20_000,
  40_000,
  50_000,
  100_000,
  200_000,
  400_000,
  500_000,
  1_000_000,
  2_000_000,
  4_000_000,
  5_000_000,
  10_000_000,
  20_000_000,
  25_000_000,
  50_000_000,
  100_000_000,
];
const FALLBACK_CHANNEL_COUNTS = [1, 2, 4, 8, 16, 24, 32];
const FALLBACK_THRESHOLD_VOLTAGES = [0.8, 1.0, 1.2, 1.5, 1.8, 2.0, 2.5, 3.0, 3.3, 5.0];
  const RANGE_COLORS = [
  "hsl(334, 58%, 53%)",
  "hsl(150, 100%, 30%)",
  "hsl(198, 70%, 50%)",
  "hsl(7, 69%, 54%)",
];

function clampSidebarPanelWidth(width: number) {
  const maxWidth =
    typeof window === "undefined"
      ? SIDEBAR_DEFAULT_WIDTH
      : Math.max(
          SIDEBAR_MIN_WIDTH,
          window.innerWidth - SIDEBAR_TABS_CHANGER_WIDTH - GRAPH_ROW_LABEL_MAX_WIDTH - GRAPH_MIN_WIDTH,
        );
  return Math.max(SIDEBAR_MIN_WIDTH, Math.min(maxWidth, Math.round(width)));
}

function clampFixedPopoverRect(
  anchorRect: DOMRect,
  width: number,
  height: number,
  options: { align?: "start" | "end"; gap?: number } = {},
) {
  const align = options.align ?? "end";
  const gap = options.gap ?? 6;
  const viewportWidth = typeof window === "undefined" ? width + 16 : window.innerWidth;
  const viewportHeight = typeof window === "undefined" ? height + 16 : window.innerHeight;
  const preferredLeft = align === "start" ? anchorRect.left : anchorRect.right - width;
  const preferredTop = anchorRect.bottom + gap;
  const top =
    preferredTop + height > viewportHeight - 8
      ? Math.max(8, anchorRect.top - height - gap)
      : Math.max(8, preferredTop);
  return {
    left: Math.max(8, Math.min(preferredLeft, viewportWidth - width - 8)),
    top,
  };
}

// Labels are i18next keys in the `panels` namespace rather than display text, so
// a panel title follows the active language.
const panelMeta: Record<
  SidebarPanel,
  {
    labelKey: string;
    iconUrl: string;
  }
> = {
  devices: { labelKey: "devices", iconUrl: devicesIcon },
  recordingSettings: { labelKey: "recordingSettings", iconUrl: recordingSettingsIcon },
  analyzers: { labelKey: "analyzers", iconUrl: analyzersIcon },
  cursors: { labelKey: "cursors", iconUrl: cursorsIcon },
  measurements: { labelKey: "measurements", iconUrl: measurementsIcon },
  timingMarkers: { labelKey: "timingMarkers", iconUrl: timingMarkersIcon },
  extensions: { labelKey: "extensions", iconUrl: extensionsIcon },
  mcp: { labelKey: "mcp", iconUrl: mcpIcon },
  remote: { labelKey: "remote", iconUrl: remoteIcon },
  notes: { labelKey: "notes", iconUrl: notesIcon },
  advanced: { labelKey: "advanced", iconUrl: advancedIcon },
};

function defaultSettings(deviceId: string): CaptureSettings {
  return {
    device_id: deviceId,
    sample_rate_hz: 25_000_000,
    channel_count: 8,
    enabled_channels: Array.from({ length: 8 }, (_, index) => index),
    duration_ms: 10,
    buffer_size_mb: defaultBufferSizeMb(deviceId),
    decode_cross: true,
    threshold_volts: 2.0,
    external_trigger_mode: "Close",
    mode: "Stream",
    trigger_enabled: false,
    trigger_channel: 0,
    trigger_kind: "Rising",
    trigger_high_mask: 0,
    trigger_low_mask: 0,
    trigger_position_percent: 50,
    glitch_filter_enabled: false,
    clock_edge: false,
    trigger_out_enabled: false,
  };
}

function defaultBufferSizeMb(deviceId: string) {
  const bytes = deviceId === DEFAULT_DEVICE_ID || deviceId.toLowerCase().includes("demo")
    ? DEFAULT_DEMO_BUFFER_SIZE_MB
    : DEFAULT_BUFFER_SIZE_MB;
  return currentRemoteRuntime() ? Math.min(bytes, 512) : bytes;
}

function backendCaptureMode(mode: UiRecordingMode): CaptureSettings["mode"] {
  // A triggered recording must use the FPGA's finite buffer path so the
  // programmed post-trigger window can stop deterministically.
  return mode === "FreeRun" ? "Stream" : "Buffer";
}

function captureTriggerKind(edge: UiTriggerEdge): CaptureTriggerKind {
  if (edge === "Falling Edge") return "Falling";
  if (edge === "High Pulse") return "High";
  if (edge === "Low Pulse") return "Low";
  return "Rising";
}

export function settingsFromDeviceSettings(session: UiSession, deviceId: string): CaptureSettings {
  const deviceSettings = session.deviceSettings;
  // The browser physical adapter only supports a finite DDR window today. Use
  // a finite preview capture for the browser demo as well, rather than making
  // the demo allocate against its multi-gigabyte streaming buffer setting.
  const captureMode = isWebUsbRuntime() ? "Buffer" : backendCaptureMode(deviceSettings.captureMode);
  const sampleRateHz =
    deviceSettings.captureMode === "Trigger" && deviceSettings.triggerSamplingEnabled
      ? deviceSettings.triggerSamplingRateHz
      : session.settings.sample_rate_hz;
  const triggerWindowMs = Math.max(
    0,
    deviceSettings.singleShotPreTriggerMs + deviceSettings.singleShotPostTriggerMs,
  );
  const triggerPositionPercent =
    triggerWindowMs > 0
      ? Math.round((Math.max(0, deviceSettings.singleShotPreTriggerMs) / triggerWindowMs) * 100)
      : 50;
  const enabledChannels = enabledChannelIndexes(
    deviceSettings.digitalChannels,
    session.settings.channel_count,
  );
  const triggerMasks = (deviceSettings.triggerConditions ?? []).reduce(
    (masks, condition, channel) => {
      if (channel === deviceSettings.triggerChannel || channel >= session.settings.channel_count) return masks;
      if (!enabledChannels.includes(channel)) return masks;
      const bit = 2 ** channel;
      if (condition === "High") masks.high += bit;
      if (condition === "Low") masks.low += bit;
      return masks;
    },
    { high: 0, low: 0 },
  );
  return {
    ...session.settings,
    clock_edge: deviceSettings.clockNegedge,
    device_id: deviceId,
    buffer_size_mb: deviceSettings.bufferSizeMb,
    duration_ms: deviceSettings.captureMode === "Trigger" ? Math.max(1, triggerWindowMs) : session.settings.duration_ms,
    enabled_channels: enabledChannels,
    external_trigger_mode: deviceSettings.externalTriggerMode,
    glitch_filter_enabled: deviceSettings.glitchFilterEnabled,
    mode: captureMode,
    sample_rate_hz: sampleRateHz,
    trigger_channel: deviceSettings.triggerChannel,
    trigger_enabled: deviceSettings.captureMode === "Trigger",
    trigger_kind: captureTriggerKind(deviceSettings.triggerEdge),
    trigger_high_mask: triggerMasks.high,
    trigger_low_mask: triggerMasks.low,
    trigger_position_percent: Math.max(0, Math.min(100, triggerPositionPercent)),
    trigger_out_enabled: deviceSettings.triggerOutEnabled,
  };
}

function hardwareModesForCaptureMode(
  capabilities: HardwareCaptureCapabilities | null | undefined,
  mode: CaptureSettings["mode"],
) {
  if (!capabilities) return [];
  const stream = mode === "Stream";
  return capabilities.channel_modes.filter((channelMode) => channelMode.stream === stream);
}


function channelCountOptionsForCapabilities(
  capabilities: HardwareCaptureCapabilities | null | undefined,
  mode: CaptureSettings["mode"],
  current?: number,
) {
  const maxChannels = maxChannelsForCapabilities(capabilities, mode);
  const options = FALLBACK_CHANNEL_COUNTS.filter((count) => count <= maxChannels);
  for (const channelMode of hardwareModesForCaptureMode(capabilities, mode)) {
    if (channelMode.channels >= 1 && channelMode.channels <= maxChannels) {
      options.push(channelMode.channels);
    }
  }
  if (current != null && current >= 1 && current <= maxChannels) options.push(current);
  if (maxChannels > 0 && !options.includes(maxChannels)) options.push(maxChannels);
  return uniqueSortedNumbers(options);
}

function sampleRateOptionsForCapabilities(
  capabilities: HardwareCaptureCapabilities | null | undefined,
  mode: CaptureSettings["mode"],
  channelCount: number,
) {
  if (!capabilities) return FALLBACK_SAMPLE_RATES;
  const matchingModes = hardwareModesForCaptureMode(capabilities, mode).filter(
    (channelMode) => channelMode.channels >= channelCount,
  );
  const rates =
    matchingModes.length > 0
      ? matchingModes.flatMap((channelMode) => channelMode.sample_rates)
      : capabilities.sample_rates;
  return uniqueSortedNumbers(rates.length > 0 ? rates : FALLBACK_SAMPLE_RATES);
}

function sampleRateSelectOptionsForCapabilities(
  capabilities: HardwareCaptureCapabilities | null | undefined,
  mode: CaptureSettings["mode"],
  channelCount: number,
  current: number,
) {
  const options = sampleRateOptionsForCapabilities(capabilities, mode, channelCount);
  if (!options.includes(current)) return uniqueSortedNumbers([...options, current]);
  return options;
}

function thresholdOptionsForCapabilities(
  capabilities: HardwareCaptureCapabilities | null | undefined,
  current: number,
) {
  const configured = capabilities?.threshold_volts?.filter((voltage) => Number.isFinite(voltage) && voltage > 0) ?? [];
  return uniqueSortedNumbers([...FALLBACK_THRESHOLD_VOLTAGES, ...configured, current]);
}

function selectedHardwareChannelMode(
  capabilities: HardwareCaptureCapabilities | null | undefined,
  mode: CaptureSettings["mode"],
  channelCount: number,
  sampleRateHz: number,
): HardwareChannelModeInfo | null {
  const modes = hardwareModesForCaptureMode(capabilities, mode);
  if (modes.length === 0) return null;
  const maxChannels = Math.max(1, ...modes.map((channelMode) => channelMode.channels));
  const effectiveChannelCount = Math.max(1, Math.min(channelCount, maxChannels));
  const capableModes = modes.filter((channelMode) => channelMode.channels >= effectiveChannelCount);
  const inRange = capableModes
    .filter(
      (channelMode) =>
        sampleRateHz >= channelMode.min_sample_rate_hz && sampleRateHz <= channelMode.max_sample_rate_hz,
    )
    .sort(
      (left, right) =>
        left.channels - right.channels || left.max_sample_rate_hz - right.max_sample_rate_hz,
    );
  if (inRange[0]) return inRange[0];
  return (
    capableModes.sort(
      (left, right) =>
        right.max_sample_rate_hz - left.max_sample_rate_hz || left.channels - right.channels,
    )[0] ?? null
  );
}

export function clampCaptureSettingsToCapabilities(
  settings: CaptureSettings,
  capabilities: HardwareCaptureCapabilities | null | undefined,
): CaptureSettings {
  if (!capabilities) return settings;
  const mode = settings.mode;
  const maxChannels = maxChannelsForCapabilities(capabilities, mode);
  const channelCount = Math.max(1, Math.min(settings.channel_count, maxChannels));
  const enabledChannels = settings.enabled_channels.filter(
    (channel, index, channels) =>
      Number.isInteger(channel) &&
      channel >= 0 &&
      channel < channelCount &&
      channels.indexOf(channel) === index,
  );
  const selectedMode = selectedHardwareChannelMode(
    capabilities,
    mode,
    channelCount,
    settings.sample_rate_hz,
  );
  const boundedSampleRate = selectedMode
    ? Math.max(
        selectedMode.min_sample_rate_hz,
        Math.min(settings.sample_rate_hz, selectedMode.max_sample_rate_hz),
      )
    : settings.sample_rate_hz;
  return {
    ...settings,
    channel_count: channelCount,
    enabled_channels: enabledChannels,
    sample_rate_hz: nearestSampleRate(
      sampleRateOptionsForCapabilities(capabilities, mode, channelCount),
      boundedSampleRate,
    ),
  };
}

function nearestSampleRate(sampleRates: number[], target: number) {
  if (sampleRates.length === 0) return target;
  return sampleRates.reduce((nearest, rate) =>
    Math.abs(rate - target) < Math.abs(nearest - target) ? rate : nearest,
  );
}

function uniqueSortedNumbers(values: number[]) {
  return Array.from(new Set(values.filter((value) => Number.isFinite(value)))).sort((left, right) => left - right);
}

function makeDigitalChannels(channelCount: number) {
  return Array.from({ length: 32 }, (_, index) => index < channelCount);
}

function enabledChannelIndexes(channels: boolean[], channelCount: number) {
  return channels
    .slice(0, Math.max(1, channelCount))
    .flatMap((enabled, index) => (enabled ? [index] : []));
}

function metadataEnabledChannels(metadata: CaptureSummary["metadata"]) {
  const channels = metadata.enabled_channels ?? [];
  return channels.length > 0
    ? channels.filter(
        (channel, index) =>
          Number.isInteger(channel) &&
          channel >= 0 &&
          channel < metadata.channel_count &&
          channels.indexOf(channel) === index,
      )
    : Array.from({ length: metadata.channel_count }, (_, index) => index);
}

function digitalChannelsForMetadata(metadata: CaptureSummary["metadata"]) {
  const enabled = new Set(metadataEnabledChannels(metadata));
  return Array.from({ length: 32 }, (_, index) => enabled.has(index));
}

function makeHiddenDigitalChannels(existing: boolean[] = []) {
  return Array.from({ length: 32 }, (_, index) => existing[index] ?? false);
}

function channelLabelsForCount(channelCount: number, existing: string[] = []) {
  return Array.from({ length: Math.max(1, channelCount) }, (_, index) => existing[index] ?? `D${index}`);
}

function channelOrderForCount(channelCount: number, existing: number[] = []) {
  const count = Math.max(1, channelCount);
  const validExisting = existing.filter(
    (channel, index) => Number.isInteger(channel) && channel >= 0 && channel < count && existing.indexOf(channel) === index,
  );
  const missing = Array.from({ length: count }, (_, index) => index).filter((channel) => !validExisting.includes(channel));
  return [...validExisting, ...missing];
}

function captureChannelLimit(session: UiSession) {
  return Math.max(
    1,
    session.summary?.metadata.channel_count ?? 0,
    session.settings.channel_count,
    highestEnabledDigitalChannel(session.deviceSettings.digitalChannels) + 1,
  );
}

function isDigitalChannelEnabled(session: UiSession, channelIndex: number) {
  return session.deviceSettings.digitalChannels[channelIndex] ?? channelIndex < session.settings.channel_count;
}

function visibleDigitalChannelIndexes(session: UiSession) {
  const limit = captureChannelLimit(session);
  const order = channelOrderForCount(limit, session.channelOrder);
  return order.filter(
    (index) => isDigitalChannelEnabled(session, index) && !(session.hiddenDigitalChannels[index] ?? false),
  );
}

function highestEnabledDigitalChannel(channels: boolean[], fallback = 0) {
  return channels.reduce((highest, enabled, index) => (enabled ? index : highest), fallback);
}

function tileForVisibleChannels(tile: WaveformTile | null, channelIndexes: number[], labels: string[]) {
  if (!tile) return null;
  const channelsByIndex = new Map(tile.channels.map((channel) => [channel.channel, channel]));
  return {
    ...tile,
    channels: channelIndexes.map((channelIndex) => {
      const channel = channelsByIndex.get(channelIndex);
      if (!channel) {
        return {
          channel: channelIndex,
          label: labels[channelIndex] ?? `D${channelIndex}`,
          bins: [],
          segments: [],
          rising_edges: [],
          falling_edges: [],
        };
      }
      return {
        ...channel,
        label: labels[channelIndex] ?? channel.label,
      };
    }),
  };
}

function captureCompletionMessage(summary: CaptureSummary): string {
  if (summary.stream_interrupted) return i18n.t("status:captureStreamInterrupted");
  const report = summary.protocol_trigger;
  if (!report) return i18n.t("status:captureComplete");
  return i18n.t(`analyzers:protocolTriggerResult.${report.status}`) +
    (report.trigger_sample !== null && !report.pre_trigger_complete
      ? ` ${i18n.t("analyzers:protocolTriggerShortPre")}` : "");
}

function summaryWithLabels(summary: CaptureSummary, labels: string[]): CaptureSummary {
  return {
    ...summary,
    metadata: {
      ...summary.metadata,
      labels: channelLabelsForCount(summary.metadata.channel_count, labels),
    },
  };
}

function syncSessionWithEffectiveCaptureMetadata(session: UiSession, summary: CaptureSummary): UiSession {
  const enabledChannels = metadataEnabledChannels(summary.metadata);
  const triggerChannel = enabledChannels.includes(session.deviceSettings.triggerChannel)
    ? session.deviceSettings.triggerChannel
    : (enabledChannels[0] ?? 0);
  return {
    ...session,
    selectedDevice: summary.metadata.source_device || session.selectedDevice,
    settings: {
      ...session.settings,
      device_id: summary.metadata.source_device || session.settings.device_id,
      sample_rate_hz: summary.metadata.sample_rate_hz,
      channel_count: summary.metadata.channel_count,
      enabled_channels: enabledChannels,
    },
    deviceSettings: {
      ...session.deviceSettings,
      digitalChannels: digitalChannelsForMetadata(summary.metadata),
      triggerChannel,
    },
    channelLabels: channelLabelsForCount(summary.metadata.channel_count, session.channelLabels),
  };
}

function clearCapture(session: UiSession, message: string): UiSession {
  return { ...session, busy: false, summary: null, tile: null, progress: null, memoryUsage: null, workbenchSnapshot: null, message };
}

function applyLiveCaptureSummary(session: UiSession, summary: CaptureSummary): UiSession {
  const syncedSession = syncSessionWithEffectiveCaptureMetadata(session, summary);
  const previousSamples = session.summary?.metadata.sample_count ?? 0;
  const wasFollowingLiveEdge =
    previousSamples === 0 ||
    session.viewportStart + session.viewportSamples >=
      previousSamples - Math.max(1, Math.round(session.viewportSamples * 0.05));
  const requestedViewportSamples =
    session.liveViewportMode === "auto"
      ? defaultCaptureViewportSamples(
          summary.metadata.sample_count,
          summary.metadata.sample_rate_hz,
        )
      : session.viewportSamples;
  const requestedViewportStart = session.liveViewportMode === "auto" || wasFollowingLiveEdge
    ? summary.metadata.sample_count - requestedViewportSamples
    : session.viewportStart;
  const viewport = normalizeLiveCaptureViewport(
    requestedViewportStart,
    requestedViewportSamples,
    summary.metadata.sample_count,
    summary.metadata.sample_rate_hz,
    session.viewportMaxSamples ?? undefined,
  );

  return {
    ...syncedSession,
    summary: summaryWithLabels(summary, syncedSession.channelLabels),
    viewportStart: viewport.start,
    viewportSamples: viewport.samples,
    viewportMaxSamples: session.viewportMaxSamples,
    message: session.analyzerTrigger.enabled && session.busy
      ? i18n.t(summary.metadata.trigger?.protocol ? "analyzers:protocolTriggerCollecting" : "analyzers:protocolTriggerWaiting")
      : i18n.t("status:capturing"),
  };
}

function initialCaptureViewport(summary: CaptureSummary) {
  const totalSamples = Math.max(1, summary.metadata.sample_count);
  const viewportMaxSamples = maximumDataViewportSamples(
    totalSamples,
    summary.metadata.sample_rate_hz,
  );
  const viewportSamples = defaultCaptureViewportSamples(
    summary.metadata.sample_count,
    summary.metadata.sample_rate_hz,
  );
  const triggerSample = summary.metadata.trigger?.sample_index;
  const viewportStart =
    triggerSample == null
      ? 0
      : Math.max(0, Math.min(totalSamples - viewportSamples, triggerSample - viewportSamples / 2));
  return { viewportMaxSamples, viewportSamples, viewportStart };
}

function completedCaptureViewport(
  session: UiSession,
  summary: CaptureSummary,
  panToTrigger: boolean,
) {
  const totalSamples = Math.max(1, summary.metadata.sample_count);
  // Data limit only — deliberately NOT `maximumDataViewportSamples`.
  //
  // That helper takes `max(total / 0.4, sample_rate * 500s)`, and the 500 s is a
  // LIVE reserve: room to keep zooming while samples are still arriving. At
  // 25 MHz it is 12.5 billion samples, so applying it to a finished capture
  // handed the user a viewport 24x wider than their data. A capture of
  // 506,724,352 samples ended up framed at 12,499,675,760 — almost exactly the
  // live ceiling — with the trace squeezed into a fortieth of the width and the
  // disturbance they were looking for reduced to a sub-pixel sliver.
  //
  // A finished capture is bounded by its own length. The reserve still applies
  // while `busy`, via `initialCaptureViewport`.
  const dataViewportMaxSamples = maximumCaptureViewportSamples(totalSamples);
  if (session.liveViewportMode === "manual") {
    // The user took control of the view, so keep the window they chose — but
    // bounded by what this capture can actually fill.
    //
    // "Manual" only says they moved it; it does not say the width is meaningful
    // once the capture has stopped. While the capture streamed, the window was
    // allowed to reach the live reserve (500 s at 25 MHz), and preserving that
    // width here framed a nine-second capture at five hundred seconds: the trace
    // came back squeezed into a fortieth of the window, with the disturbance the
    // user was looking for reduced to a sub-pixel sliver. That is the case the
    // overview exists to rule out. The span is pulled back to the data limit; the
    // start is re-derived from the same centre so the view does not jump.
    const viewport = normalizeCaptureViewport(
      session.viewportStart,
      session.viewportSamples,
      totalSamples,
      dataViewportMaxSamples,
    );
    return {
      viewportMaxSamples: dataViewportMaxSamples,
      viewportSamples: viewport.samples,
      viewportStart: viewport.start,
    };
  }
  if (panToTrigger) {
    return {
      ...initialCaptureViewport(summary),
      viewportMaxSamples: dataViewportMaxSamples,
    };
  }
  // The capture just finished and the user never took control of the view, so
  // show them what they captured rather than leaving them parked on the trailing
  // window they were following while it streamed in. `preserveCaptureViewport`
  // used to run here, which kept that trailing window — a finished capture
  // therefore opened showing only its last second, with no overview of the rest.
  const preview = normalizeCaptureViewport(
    0,
    previewCaptureViewportSamples(
      summary.metadata.sample_count,
      summary.metadata.sample_rate_hz,
    ),
    totalSamples,
    dataViewportMaxSamples,
  );
  return {
    viewportMaxSamples: dataViewportMaxSamples,
    viewportSamples: preview.samples,
    viewportStart: preview.start,
  };
}

function applyCaptureTrigger(session: UiSession, trigger: CaptureTriggerMetadata): UiSession {
  const triggerMarker = {
    color: "orange2" as const,
    graphPopupOpen: null,
    id: "capture-trigger",
    isCaptureTrigger: true,
    isExpanded: false,
    label: "Trigger",
    note: trigger.protocol
      ? i18n.t("analyzers:protocolTriggerMarker", { protocol: trigger.protocol, channel: trigger.channel })
      : `D${trigger.channel} ${trigger.kind?.toLowerCase() ?? ""} edge`,
    sample: Math.max(0, Math.round(trigger.sample_index)),
    selected: false,
    type: "single" as const,
  };
  return {
    ...session,
    summary: session.summary
      ? {
          ...session.summary,
          metadata: { ...session.summary.metadata, trigger },
        }
      : session.summary,
    timingMarkers: [...session.timingMarkers.filter((marker) => !marker.isCaptureTrigger), triggerMarker],
    message: trigger.protocol
      ? i18n.t("analyzers:protocolTriggerMatchedLive", { protocol: trigger.protocol })
      : `Triggered on D${trigger.channel} (${trigger.kind})`,
  };
}

function applyTrimmedCapture(
  session: UiSession,
  summary: CaptureSummary,
  trimStart: number,
  mode: "before" | "after" | "offscreen",
): UiSession {
  const labels = channelLabelsForCount(summary.metadata.channel_count, session.channelLabels);
  const totalSamples = Math.max(1, summary.metadata.sample_count);
  const shiftSample = (sample: number) => Math.max(0, Math.min(totalSamples, Math.round(sample - trimStart)));
  const shiftPoint = (sample: number) => Math.max(0, Math.min(totalSamples - 1, Math.round(sample - trimStart)));
  const viewportSamples = Math.max(1, Math.min(totalSamples, session.viewportSamples));

  return {
    ...session,
    analyzers: session.analyzers.map((analyzer) => ({
      ...analyzer,
      protocolBubbles: [],
      decodedFrameCount: 0,
      decodedFrames: [],
      decodedFramesComplete: false,
      decodedDecodeSignature: null,
      previousFrame: null,
      nextFrame: null,
      renderedTracks: [],
      renderedViewport: null,
      renderedDecodeSignature: null,
      renderBusy: false,
      renderProgress: 0,
      decodeBusy: false,
      decodeProgress: 0,
      highlightedFrameIndex: null,
    })),
    channelLabels: labels,
    cursorState: defaultCursorState(totalSamples, summary.metadata.channel_count),
    message:
      mode === "before"
        ? i18n.t("status:deletedBeforePoint")
        : mode === "after"
          ? i18n.t("status:deletedAfterPoint")
          : i18n.t("status:deletedOffScreen"),
    rangePlacement: null,
    timingMarkerPlacement: null,
    rangeMeasurements: session.rangeMeasurements
      .map((range) => {
        const startSample = shiftSample(range.startSample);
        const endSample = shiftSample(range.endSample);
        return {
          ...range,
          startSample: Math.min(startSample, endSample),
          endSample: Math.max(startSample, endSample),
          measurementError: null,
          measurementStats: null,
          measurementStatsBusy: false,
          measurementStatsKey: null,
          measurements: ensureRangeMeasurementIds(range.measurements),
          tooltipPosition: range.tooltipPosition ?? null,
        };
      })
      .filter((range) => range.endSample > range.startSample),
    summary: summaryWithLabels(summary, labels),
    tile: null,
    timingMarkers: session.timingMarkers
      .map((marker) => {
        const sample = shiftPoint(marker.sample);
        const endSample = marker.endSample == null ? undefined : Math.max(sample + 1, shiftSample(marker.endSample));
        return {
          ...normalizeTimingMarker(marker, Number(marker.label) || 0),
          sample,
          endSample: endSample == null ? undefined : Math.min(totalSamples, endSample),
          graphPopupOpen: null,
        };
      })
      .filter((marker) => marker.type === "single" || (marker.endSample ?? marker.sample + 1) > marker.sample),
    annotationEditor: null,
    selectedAnnotationId: null,
    waveformAnnotations: trimWaveformAnnotations(session.waveformAnnotations, trimStart, totalSamples),
    viewportSamples,
    viewportStart: 0,
  };
}

function isDemoDevice(deviceId: string) {
  return deviceId.startsWith("fake:");
}

function analogChannelsForDevice(
  deviceId: string,
  existing?: Partial<UiAnalogChannelSettings>[],
  preserveExisting = false,
  capabilities?: HardwareCaptureCapabilities | null,
) {
  return analogChannelsForCapabilities(
    capabilities,
    preserveExisting ? existing : [],
    isDemoDevice(deviceId) ? 4 : 0,
  );
}

function defaultDeviceSettings(
  channelCount: number,
  bufferSizeMb = DEFAULT_BUFFER_SIZE_MB,
  deviceId = DEFAULT_DEVICE_ID,
): UiDeviceSettings {
  return {
    analogChannels: analogChannelsForDevice(deviceId),
    analogSampleRateHz: 6_250_000,
    bufferSizeMb,
    captureMode: "FreeRun",
    clockNegedge: false,
    digitalChannels: makeDigitalChannels(channelCount),
    externalTriggerMode: "Close",
    glitchFilterEnabled: true,
    pwmDutyPercent: 50,
    pwmEffectiveDutyPercent: null,
    pwmEffectiveFrequencyHz: null,
    pwmEnabled: false,
    pwmFrequencyHz: 1_000,
    singleShotEnabled: false,
    singleShotHighResolution: false,
    singleShotPostTriggerMs: 1_000,
    singleShotPreTriggerMs: 0,
    triggerHoldoffMs: 0,
    triggerOutEnabled: false,
    triggerChannel: 0,
    triggerConditions: Array.from({ length: 32 }, () => "Ignore"),
    triggerEdge: "Rising Edge",
    triggerSamplingEnabled: false,
    triggerSamplingPriority: "Sample Rate",
    triggerSamplingRateHz: 25_000_000,
    triggerPulseWidthUs: 10,
    trimAfterCapture: true,
  };
}

function deviceSettingsForCapture(settings: CaptureSettings): UiDeviceSettings {
  const preTriggerMs = settings.duration_ms * settings.trigger_position_percent / 100;
  return {
    ...defaultDeviceSettings(settings.channel_count, settings.buffer_size_mb, settings.device_id),
    captureMode: settings.trigger_enabled ? "Trigger" : settings.mode === "Stream" ? "FreeRun" : "Timer",
    digitalChannels: Array.from({ length: 32 }, (_, channel) => channel < settings.channel_count &&
      (settings.enabled_channels.length === 0 || settings.enabled_channels.includes(channel))),
    clockNegedge: settings.clock_edge,
    externalTriggerMode: settings.external_trigger_mode,
    glitchFilterEnabled: settings.glitch_filter_enabled,
    triggerChannel: settings.trigger_channel,
    triggerOutEnabled: settings.trigger_out_enabled,
    triggerEdge: settings.trigger_kind === "Falling" ? "Falling Edge" : settings.trigger_kind === "High" ? "High Pulse" : settings.trigger_kind === "Low" ? "Low Pulse" : "Rising Edge",
    triggerConditions: Array.from({ length: 32 }, (_, channel) => {
      if (settings.trigger_high_mask & (1 << channel)) return "High";
      if (settings.trigger_low_mask & (1 << channel)) return "Low";
      return "Ignore";
    }),
    singleShotPreTriggerMs: preTriggerMs,
    singleShotPostTriggerMs: settings.duration_ms - preTriggerMs,
  };
}

export function defaultCursorState(sampleCount = 100_000, channelCount = 8): UiCursorState {
  return {
    visible: false,
    x1Sample: Math.max(0, Math.round(sampleCount * 0.25)),
    x2Sample: Math.max(1, Math.round(sampleCount * 0.75)),
    y1Channel: 0,
    y2Channel: Math.min(1, Math.max(0, channelCount - 1)),
  };
}

function createRangeMeasurement(
  session: UiSession,
  channelIndex: number,
  startSample: number,
  endSample: number,
): UiRangeMeasurement {
  const totalSamples = Math.max(1, session.summary?.metadata.sample_count ?? session.viewportSamples);
  const start = Math.max(0, Math.min(totalSamples - 1, Math.round(Math.min(startSample, endSample))));
  const end = Math.max(start + 1, Math.min(totalSamples, Math.round(Math.max(startSample, endSample))));
  const index = session.rangeMeasurements.length;
  return {
    annotationsVisible: true,
    channelIndex,
    color: RANGE_COLORS[0],
    endSample: end,
    expanded: false,
    id: `range-${Date.now()}-${index}`,
    measurementError: null,
    measurements: [...DEFAULT_DIGITAL_RANGE_MEASUREMENTS],
    measurementStats: null,
    measurementStatsBusy: false,
    measurementStatsKey: null,
    name: `M${index}`,
    note: "",
    selected: true,
    showTooltip: true,
    startSample: start,
    tooltipPosition: null,
  };
}

function createTimingMarker(
  session: UiSession,
  type: TimingMarkerKind,
  sample?: number,
  endSample?: number,
): UiTimingMarker {
  const totalSamples = session.summary?.metadata.sample_count ?? Math.max(1, session.viewportSamples);
  const center = clampSamplePoint(
    sample ?? Math.round(session.viewportStart + session.viewportSamples * 0.5),
    totalSamples,
  );
  const width = Math.max(16, Math.round(session.viewportSamples * 0.22));
  const labelNumber = getNextTimingMarkerNumber(session.timingMarkers);
  const pairEndSample = clampSamplePoint(endSample ?? center + width, totalSamples);
  const pairStart = Math.min(type === "pair" && endSample == null ? center - width : center, pairEndSample);
  const pairEnd = Math.max(type === "pair" && endSample == null ? center - width : center, pairEndSample);
  return {
    color: getDefaultTimingMarkerColor(labelNumber),
    endSample: type === "pair" ? clampSamplePoint(pairEnd, totalSamples) : undefined,
    graphPopupOpen: null,
    id: `marker-${Date.now()}-${type}-${labelNumber}`,
    isExpanded: false,
    label: `${labelNumber}`,
    note: "",
    sample: type === "pair" ? clampSamplePoint(pairStart, totalSamples) : center,
    selected: true,
    type,
  };
}

export function createTimingMarkerPlacement(
  session: UiSession,
  type: TimingMarkerKind,
  sample?: number,
): UiTimingMarkerPlacement {
  const labelNumber = getNextTimingMarkerNumber(session.timingMarkers);
  const totalSamples = session.summary?.metadata.sample_count ?? Math.max(1, session.viewportSamples);
  return {
    color: getDefaultTimingMarkerColor(labelNumber),
    id: `marker-temp-${Date.now()}-${type}-${labelNumber}`,
    label: `${labelNumber}`,
    placingSide: "start",
    sample: clampSamplePoint(
      sample ?? Math.round(session.viewportStart + session.viewportSamples * 0.5),
      totalSamples,
    ),
    type,
  };
}

function clampSamplePoint(sample: number, totalSamples: number) {
  return Math.max(0, Math.min(Math.max(0, totalSamples - 1), Math.round(sample)));
}

export function makeSession(id: string, name: string, deviceId: string, source?: UiSession): UiSession {
  const settings = source ? { ...source.settings, device_id: deviceId } : defaultSettings(deviceId);
  const preserveSourceAnalogChannels = source?.selectedDevice === deviceId;
  return {
    id,
    name,
    readOnly: false,
    selectedDevice: deviceId,
    settings,
    deviceSettings: source
      ? {
          ...source.deviceSettings,
          analogChannels: preserveSourceAnalogChannels
            ? cloneAnalogChannels(source.deviceSettings.analogChannels)
            : [],
          analogSampleRateHz: source.deviceSettings.analogSampleRateHz ?? 6_250_000,
          digitalChannels: [...source.deviceSettings.digitalChannels],
        }
      : defaultDeviceSettings(settings.channel_count, settings.buffer_size_mb, deviceId),
    channelOrder: channelOrderForCount(32, source?.channelOrder),
    channelLabels: source
      ? channelLabelsForCount(settings.channel_count, source.channelLabels)
      : channelLabelsForCount(settings.channel_count),
    channelHeights: source
      ? makeSaleaeDigitalRowHeights(32, source.channelHeights ?? [])
      : makeSaleaeDigitalRowHeights(),
    hiddenDigitalChannels: makeHiddenDigitalChannels(source?.hiddenDigitalChannels),
    manualChannelLayout: source?.manualChannelLayout ?? false,
    showInteractiveMeasurement: source?.showInteractiveMeasurement ?? true,
    graphScrollTop: 0,
    summary: null,
    progress: null,
    memoryUsage: null,
    tile: null,
    cursorState: source
      ? { ...source.cursorState }
      : defaultCursorState(100_000, settings.channel_count),
    canvasWidth: 1000,
    viewportStart: 0,
    viewportSamples: 50_000,
    viewportMaxSamples: null,
    liveViewportMode: "auto",
    diagnostics: [],
    busy: false,
    message: i18n.t("status:ready"),
    analyzers: source
      ? source.analyzers.map((analyzer, index) => ({
          ...analyzer,
          id: `${id}-analyzer-${index}`,
          protocolBubbles: [],
          decodedFrameCount: 0,
          decodedFrames: [],
          decodedFramesComplete: false,
          decodedDecodeSignature: null,
          previousFrame: null,
          nextFrame: null,
          renderedTracks: [],
          renderedViewport: null,
          renderedDecodeSignature: null,
          renderBusy: false,
          renderProgress: 0,
          decodeBusy: false,
          decodeProgress: 0,
          highlightedFrameIndex: null,
        }))
      : [],
    analyzerDataPane: "table",
    analyzerTrigger: source ? {
      ...source.analyzerTrigger,
      analyzerId: source.analyzers.some((analyzer) => analyzer.id === source.analyzerTrigger.analyzerId)
        ? `${id}-analyzer-${source.analyzers.findIndex((analyzer) => analyzer.id === source.analyzerTrigger.analyzerId)}` : "",
    } : defaultProtocolTrigger(),
    rangePlacement: null,
    rangeMeasurements: [],
    timingMarkerPlacement: null,
    timingMarkers: [],
    notes: "",
    selectedAnnotationId: null,
    waveformAnnotations: [],
    workbenchSnapshot: null,
    annotationEditor: null,
  };
}

function highlightAnalyzerFrameInSession(
  session: UiSession,
  analyzerId: string,
  frameId: number | null,
) {
  let changed = false;
  const analyzers = session.analyzers.map((analyzer) => {
    const highlightedFrameIndex = analyzer.id === analyzerId ? frameId : null;
    if (analyzer.highlightedFrameIndex === highlightedFrameIndex) return analyzer;
    changed = true;
    return { ...analyzer, highlightedFrameIndex };
  });
  return changed ? { ...session, analyzers } : session;
}

function findAnalyzerRenderedTrackFrameById(
  analyzer: UiAnalyzerInstance,
  frameId: number,
): DecodedFrame | AnalyzerFrameRef | null {
  for (const track of analyzer.renderedTracks) {
    if (track.previous_frame_ref?.frame_id === frameId) return track.previous_frame_ref;
    if (track.previous_frame?.frame_id === frameId) return track.previous_frame;
    for (const frame of track.frame_refs ?? []) {
      if (frame.frame_id === frameId) return frame;
    }
    for (const frame of track.frames) {
      if (frame.frame_id === frameId) return frame;
    }
    if (track.next_frame_ref?.frame_id === frameId) return track.next_frame_ref;
    if (track.next_frame?.frame_id === frameId) return track.next_frame;
  }
  return null;
}

interface SidebarPanelAllowed {
  /** i18next key in the `panels` namespace, not display text. */
  disabledReasonKey?: string;
  isSelectable: boolean;
  isVisible: boolean;
}

function isMsoSession(session: UiSession | null | undefined) {
  if (!session) return false;
  const source = `${session.selectedDevice} ${session.summary?.metadata.source_device ?? ""}`.toLowerCase();
  return source.includes("mso") || source.includes("logic pro");
}

export function getSidebarPanelAllowed(
  panel: SidebarPanel,
  session: UiSession | null | undefined,
  options: { showAdvanced?: boolean; remote?: boolean } = {},
): SidebarPanelAllowed {
  if (options.remote && ["extensions", "mcp", "remote"].includes(panel)) {
    return { isSelectable: false, isVisible: true, disabledReasonKey: "disabledRemoteHostOnly" };
  }
  if (isWebUsbRuntime() && ["extensions", "mcp", "remote", "advanced"].includes(panel)) {
    return { isSelectable: false, isVisible: false };
  }
  const hasActiveSession = Boolean(session);
  const isMso = isMsoSession(session);

  if (panel === "recordingSettings") {
    return {
      disabledReasonKey: isMso ? undefined : "disabledRecordingSettings",
      isSelectable: hasActiveSession && isMso,
      isVisible: !hasActiveSession || isMso,
    };
  }

  if (panel === "cursors") {
    return {
      disabledReasonKey: isMso ? undefined : "disabledCursors",
      isSelectable: hasActiveSession && isMso,
      isVisible: isMso,
    };
  }

  if (panel === "extensions" || panel === "mcp" || panel === "remote") {
    return { isSelectable: true, isVisible: true };
  }

  if (panel === "advanced") {
    // App-level settings, useful with or without a capture open. Ships visible;
    // the preference is the hidden escape hatch (ctrl+alt+shift+a).
    const show = options.showAdvanced ?? true;
    return {
      disabledReasonKey: show ? undefined : "disabledAdvanced",
      isSelectable: show,
      isVisible: show,
    };
  }

  return {
    disabledReasonKey: hasActiveSession ? undefined : "disabledNoSession",
    isSelectable: hasActiveSession,
    isVisible: true,
  };
}

export default function App({ remote, remoteOnline = true, onRemoteLogout }: {
  remote?: RemoteRuntime;
  remoteOnline?: boolean;
  onRemoteLogout?: () => void;
} = {}) {
  const { t } = useTranslation();
  const { t: panelsT } = useTranslation("panels");
  const { t: statusT } = useTranslation("status");
  const { t: annotationsT } = useTranslation("annotations");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [deviceCapabilitiesById, setDeviceCapabilitiesById] = useState<Record<string, HardwareCaptureCapabilities>>({});
  const [deviceCapabilityErrorsById, setDeviceCapabilityErrorsById] = useState<Record<string, string>>({});
  const [draftSelectedDevice, setDraftSelectedDevice] = useState(DEFAULT_DEVICE_ID);
  const [sessions, setSessions] = useState<UiSession[]>([]);
  const [extensions, setExtensions] = useState<UiExtensionRecord[]>(loadUiExtensions);
  const [remoteHlaExtensionsByHost, setRemoteHlaExtensionsByHost] = useState<Record<string, UiExtensionRecord[]>>({});
  const [sigrokCatalog, setSigrokCatalog] = useState<SigrokDecoderCatalog | null>(null);
  const [saleaeCatalog, setSaleaeCatalog] = useState<SigrokDecoderCatalog | null>(null);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [selectedPanel, setSelectedPanel] = useState<SidebarPanel | undefined>(undefined);
  const [sidebarPanelWidth, setSidebarPanelWidth] = useState(SIDEBAR_DEFAULT_WIDTH);
  const [footerPopover, setFooterPopover] = useState<FooterPopover>(null);
  const [editingChannel, setEditingChannel] = useState<number | null>(null);
  const [channelReorderActive, setChannelReorderActive] = useState(false);
  const [channelContextMenu, setChannelContextMenu] = useState<ChannelContextMenuState | null>(null);
  const [pendingChannelTrim, setPendingChannelTrim] = useState<PendingChannelTrim | null>(null);
  const [screenshotNotification, setScreenshotNotification] = useState<ScreenshotNotification | null>(null);
  const [screenshotSettings, setScreenshotSettings] = useState(loadScreenshotSettings);
  const [themeLibrary, setThemeLibrary] = useState(loadThemeLibrary);
  const [themePreview, setThemePreview] = useState<ThemePreview | null>(null);
  const [preferences, setPreferences] = useState(loadUiPreferences);
  const [preferencesOpen, setPreferencesOpen] = useState(false);
  const [convertDialogOpen, setConvertDialogOpen] = useState(false);
  const [exportMenuOpen, setExportMenuOpen] = useState(false);
  const exportMenuRef = useRef<HTMLDivElement>(null);
  const [collabMenuOpen, setCollabMenuOpen] = useState(false);
  const collabMenuRef = useRef<HTMLDivElement>(null);
  const [collabVersion, setCollabVersion] = useState(0);
  const [collabNotice, setCollabNotice] = useState<string | null>(null);
  const [collabBusy, setCollabBusy] = useState(false);
  const [editingClientName, setEditingClientName] = useState(false);
  const [clientNameDraft, setClientNameDraft] = useState("");
  const localScratchpadSessionsRef = useRef(new Set<string>());
  const baselinePresentationRef = useRef(new Map<string, CapturePresentation>());
  const controlledSessionsRef = useRef(new Set<string>());
  const [saveSessionId, setSaveSessionId] = useState<string | null>(null);
  const [themeRevision, setThemeRevision] = useState(0);
  const [analyzerInEdit, setAnalyzerInEdit] = useState<AnalyzerEditState | null>(null);
  const [graphViewportHeight, setGraphViewportHeight] = useState(0);
  const [graphRequestEpoch, setGraphRequestEpoch] = useState(0);
  const [analyzerRenderRequestEpoch, setAnalyzerRenderRequestEpoch] = useState(0);
  const [graphViewportInteracting, setGraphViewportInteracting] = useState(false);
  const graphPointerRatioRef = useRef(0.5);
  const [startupMessage, setStartupMessage] = useState("Ready");
  // Where the backend writes its logs, what they cost, and whether recording is
  // paused. Polled because the backend owns all three and can roll a file over
  // without the webview hearing about it.
  const [logStatus, setLogStatus] = useState<LogStatus | null>(null);

  const footerRef = useRef<HTMLElement>(null);
  const graphScrollerRef = useRef<HTMLDivElement>(null);
  const channelContextMenuRef = useRef<HTMLDivElement>(null);
  const channelContextMenuSnapshotRef = useRef<ChannelContextMenuState | null>(null);
  const graphScrollFrameRef = useRef<number | null>(null);
  const pendingGraphScrollRef = useRef<{ sessionId: string; scrollTop: number } | null>(null);
  const sessionsRef = useRef<UiSession[]>([]);
  const activeSessionIdRef = useRef<string | null>(null);
  const captureSessionRef = useRef<string | null>(null);
  const mcpCaptureSessionsRef = useRef(new Set<string>());
  const dismissedRemoteSessions = useRef(new Set<string>());
  const pendingCaptureUiRef = useRef(new Map<string, PendingCaptureUiUpdate>());
  const captureUiFrameRef = useRef<number | null>(null);
  const sidebarShortcutRef = useRef<{ prefix: "m" | "n" | null; timeout: number | null }>({
    prefix: null,
    timeout: null,
  });
  const tileRequestSeq = useRef(0);
  const graphRequestInFlightRef = useRef(false);
  const graphRequestPendingRef = useRef(false);
  const graphRequestLastStartedAtRef = useRef(0);
  const analyzerRenderRequestSeq = useRef(0);
  const analyzerRenderRequestInFlightRef = useRef(false);
  const analyzerRenderRequestPendingRef = useRef(false);
  const analyzerRenderRequestLastStartedAtRef = useRef(0);
  const analyzerRenderRequestTimerRef = useRef<number | null>(null);
  const analyzerRenderRequestDirtyRef = useRef(false);
  const analyzerRequestSeq = useRef<Record<string, number>>({});
  const rangeMeasurementRequestSeq = useRef<Record<string, number>>({});
  const viewportAnimationRef = useRef<number | null>(null);
  const graphViewportInteractionSourcesRef = useRef(new Set<"animation" | "waveform">());
  const graphViewportInteractingRef = useRef(false);
  const lastPointerXRef = useRef<number | null>(null);
  const sessionCounter = useRef(1);
  const preparingDeviceIdsRef = useRef(new Set<string>());
  const screenshotInProgressRef = useRef(false);
  const devicesRef = useRef(devices);
  devicesRef.current = devices;
  const preferencesRef = useRef(preferences);
  preferencesRef.current = preferences;

  useEffect(() => {
    sessionsRef.current = sessions;
  }, [sessions]);

  useEffect(() => {
    if (remote || !isTauriRuntime()) return;
    let cancelled = false;
    const localPaths = Array.from(
      new Set(
        extensions
          .filter((item) => item.source === "Local" && item.localPath)
          .map((item) => item.localPath!),
      ),
    );
    void Promise.all([
      validateLocalExtensionPaths(localPaths).catch(() => localPaths),
      discoverLocalHlaExtensions().catch(() => []),
    ]).then(([existingPaths, discovered]) => {
      if (cancelled) return;
      setExtensions((current) => {
        const reconciled = reconcileLocalExtensionPaths(current, existingPaths);
        return mergeDiscoveredLocalExtensions(reconciled, discovered);
      });
    });
    return () => {
      cancelled = true;
    };
    // Run once on desktop startup to self-heal stale/foreign paths and discover local HLAs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [remote]);

  useEffect(() => {
    saveUiExtensions(extensions);
  }, [extensions]);

  useEffect(() => {
    persistScreenshotSettings(screenshotSettings);
  }, [screenshotSettings]);

  useEffect(() => {
    if (!screenshotNotification) return;
    const durationMs = screenshotNotification.actions?.length
      ? Math.max(SCREENSHOT_NOTIFICATION_VISIBLE_MS, 8500)
      : SCREENSHOT_NOTIFICATION_VISIBLE_MS;
    const timeout = window.setTimeout(() => {
      setScreenshotNotification((current) =>
        current?.id === screenshotNotification.id ? null : current,
      );
    }, durationMs);
    return () => window.clearTimeout(timeout);
  }, [screenshotNotification]);

  useEffect(() => {
    if (!exportMenuOpen) return;
    function handlePointerDown(event: MouseEvent) {
      if (exportMenuRef.current && !exportMenuRef.current.contains(event.target as Node)) {
        setExportMenuOpen(false);
      }
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") setExportMenuOpen(false);
    }
    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [exportMenuOpen]);

  useEffect(() => {
    if (!collabMenuOpen) return;
    function handlePointerDown(event: MouseEvent) {
      if (collabMenuRef.current && !collabMenuRef.current.contains(event.target as Node)) {
        setCollabMenuOpen(false);
        setEditingClientName(false);
      }
    }
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setCollabMenuOpen(false);
        setEditingClientName(false);
      }
    }
    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [collabMenuOpen]);

  useEffect(() => {
    if (!collabNotice) return;
    const timer = window.setTimeout(() => setCollabNotice(null), 5000);
    return () => window.clearTimeout(timer);
  }, [collabNotice]);

  useEffect(() => {
    let cancelled = false;
    const refresh = () => {
      void readLogStatus().then((status) => {
        if (!cancelled) setLogStatus(status);
      });
    };
    refresh();
    const timer = window.setInterval(refresh, LOG_STATUS_POLL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [preferences.logLevel, preferences.logPaused]);

  useEffect(() => {
    persistUiPreferences(preferences);
  }, [preferences]);


  // The advanced panel's Animation Scale feeds the glide duration. Pushed into
  // the module rather than read from preferences at gesture time so the hot path
  // stays a plain number lookup.
  useEffect(() => {
    setZoomAnimationDurationScale(preferences.animationScale);
  }, [preferences.animationScale]);

  // One verbosity for both layers: the webview filters locally and the backend
  // reloads its subscriber to match, so an exported bundle is coherent instead
  // of half-verbose. The default and the per-module overrides are sent together
  // because the backend rebuilds its filter from the whole set.
  useEffect(() => {
    setLogLevel(preferences.logLevel);
    setLogModuleLevels(preferences.logModuleLevels);
    void applyBackendLogLevels(preferences.logLevel, preferences.logModuleLevels);
  }, [preferences.logLevel, preferences.logModuleLevels]);

  useEffect(() => {
    setPaused(preferences.logPaused);
    void setLogPaused(preferences.logPaused);
  }, [preferences.logPaused]);

  // Hidden escape hatch for the advanced panel, mirroring the undocumented chord
  // the homage project keeps its developer surface behind. It gets its own
  // listener because the main shortcut handler returns early on any modifier.
  useEffect(() => {
    function handleAdvancedPanelChord(event: KeyboardEvent) {
      if (!event.ctrlKey || !event.altKey || !event.shiftKey) return;
      if (event.key.toLowerCase() !== "a") return;
      event.preventDefault();
      setPreferences((current) => ({ ...current, showAdvancedPanel: !current.showAdvancedPanel }));
    }
    document.addEventListener("keydown", handleAdvancedPanelChord);
    return () => document.removeEventListener("keydown", handleAdvancedPanelChord);
  }, []);

  useEffect(() => {
    activeSessionIdRef.current = activeSessionId;
  }, [activeSessionId]);

  useEffect(() => {
    const rememberPointerPosition = (event: PointerEvent) => {
      lastPointerXRef.current = event.clientX;
    };
    document.addEventListener("pointermove", rememberPointerPosition, { passive: true });
    return () => document.removeEventListener("pointermove", rememberPointerPosition);
  }, []);

  useEffect(() => {
    function handleResize() {
      setSidebarPanelWidth((width) => clampSidebarPanelWidth(width));
    }
    window.addEventListener("resize", handleResize);
    return () => window.removeEventListener("resize", handleResize);
  }, []);

  interface DesktopRemoteHostState {
    hostId: string;
    origin: string;
    hostLabel: string;
    runtime: RemoteRuntime;
    online: boolean;
    devices: DeviceInfo[];
  }
  const [desktopRemotes, setDesktopRemotes] = useState<DesktopRemoteHostState[]>([]);
  const desktopRemotesRef = useRef<DesktopRemoteHostState[]>([]);
  desktopRemotesRef.current = desktopRemotes;
  const desktopRemoteCleanupsRef = useRef(new Map<string, () => void>());
  const [remotePanelInitialTab, setRemotePanelInitialTab] = useState<"host" | "connect">("host");

  const activeSession = useMemo(
    () => sessions.find((session) => session.id === activeSessionId) ?? null,
    [activeSessionId, sessions],
  );
  const activeRemoteEntry = useMemo(() => {
    if (remote) {
      return {
        hostId: remote.hostId,
        origin: remote.origin,
        hostLabel: remote.hostLabel,
        runtime: remote,
        online: remoteOnline,
        devices,
      };
    }
    const parsed = parseRemoteSessionKey(activeSession?.id);
    if (!parsed) return null;
    return desktopRemotes.find((host) => host.hostId === parsed.hostId) ?? null;
  }, [remote, remoteOnline, devices, activeSession?.id, desktopRemotes]);
  const activeRemote = activeRemoteEntry?.runtime;
  const activeRemoteHostKey = activeRemote ? (activeRemote.hostId || "__standalone_remote__") : null;
  const activeRemoteOnline = activeRemoteEntry ? activeRemoteEntry.online : true;

  useLayoutEffect(() => {
    setActiveDesktopRemoteRuntime(remote ? null : (activeRemote ?? null));
    return () => {
      if (!remote) setActiveDesktopRemoteRuntime(null);
    };
  }, [remote, activeRemote]);

  const allDevices = useMemo(
    () => (remote ? devices : [...devices, ...desktopRemotes.flatMap((host) => host.devices)]),
    [remote, devices, desktopRemotes],
  );
  const sidebarDevices = activeRemoteEntry && !remote ? activeRemoteEntry.devices : devices;

  const editDisabledReason = activeRemote && (!activeRemoteOnline ? i18n.t("remote:offline")
    : !activeRemote.connection.can_edit ? i18n.t("remote:editPermissionMissing") : undefined);
  const activeHardwareBusyLock = useMemo(
    () => (activeRemote && activeSession ? activeRemote.deviceBusyByOther(activeSession.selectedDevice) : null),
    [activeRemote, activeSession?.selectedDevice, collabVersion],
  );
  const captureDisabledReason = activeRemote && (!activeRemoteOnline ? i18n.t("remote:offline")
    : !activeRemote.connection.can_capture ? i18n.t("remote:capturePermissionMissing")
    : activeHardwareBusyLock ? i18n.t("remote:hardwareBusyBy", { name: activeHardwareBusyLock.client_name })
    : activeSession?.readOnly ? i18n.t("remote:captureLocked") : undefined);
  const trimDisabledReason = activeRemote && (editDisabledReason || (activeSession && !activeRemote.owns(activeSession.id)
    ? i18n.t("remote:trimLocked") : undefined));

  useEffect(() => {
    const scroller = graphScrollerRef.current;
    if (!scroller || !activeSession) {
      setGraphViewportHeight(0);
      return;
    }

    const updateHeight = () => setGraphViewportHeight(Math.max(0, Math.floor(scroller.clientHeight)));
    const observer = new ResizeObserver(updateHeight);
    observer.observe(scroller);
    updateHeight();
    const frame = window.requestAnimationFrame(() => {
      scroller.scrollTop = activeSession.graphScrollTop;
    });
    return () => {
      window.cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, [activeSession?.id]);

  // Only the channel label column scrolls the rows.
  //
  // The waveform column and every overlay layered over it — timing markers,
  // analyzer bubbles, range bands — sit inside this same scroll container, but the
  // waveform binds its wheel listener to the canvas host. A wheel that landed on an
  // overlay therefore reached neither of them: it bubbled to the scroller and moved
  // the rows instead of zooming. Zooming the time axis and scrolling the rows are
  // separate gestures and must not be reachable from the same place.
  //
  // The listener is native rather than `onWheel` because React attaches wheel at
  // the root as passive, where `preventDefault` does nothing.
  useEffect(() => {
    const scroller = graphScrollerRef.current;
    if (!scroller) return;

    const onWheel = (event: WheelEvent) => {
      const target = event.target as HTMLElement | null;
      // Resize handles and the gaps between labels are siblings of the label
      // list. Use the column boundary too so every pixel on the left scrolls.
      const graph = scroller.querySelector<HTMLElement>(".graphViewport");
      const inLabelColumn = graph && event.clientX < graph.getBoundingClientRect().left
        && event.clientX >= scroller.getBoundingClientRect().left;
      if (inLabelColumn || target?.closest(".channelLabels, .channelResizeHandle, .labelsBackground")) {
        event.stopPropagation();
        return;
      }
      // Anywhere else in the graph: the rows must not move.
      event.preventDefault();
      // The host already saw this one and zoomed. An overlay that swallowed it
      // instead gets the wheel handed on, so the gesture still zooms there.
      if (target?.closest(".waveformCanvasHost")) return;
      const host = scroller.querySelector<HTMLElement>(".waveformCanvasHost");
      if (!host) return;
      event.stopPropagation();
      const source = event;
      host.dispatchEvent(new WheelEvent("wheel", {
        altKey: source.altKey,
        bubbles: true,
        cancelable: true,
        clientX: source.clientX,
        clientY: source.clientY,
        ctrlKey: source.ctrlKey,
        deltaMode: source.deltaMode,
        deltaX: source.deltaX,
        deltaY: source.deltaY,
        deltaZ: source.deltaZ,
        metaKey: source.metaKey,
        shiftKey: source.shiftKey,
      }));
    };

    scroller.addEventListener("wheel", onWheel, { passive: false, capture: true });
    return () => scroller.removeEventListener("wheel", onWheel, true);
  }, [activeSession?.id]);

  useEffect(() => {
    return () => {
      if (graphScrollFrameRef.current !== null) {
        window.cancelAnimationFrame(graphScrollFrameRef.current);
      }
      if (viewportAnimationRef.current !== null) {
        window.cancelAnimationFrame(viewportAnimationRef.current);
      }
    };
  }, []);

  const selectedDevice = activeSession?.selectedDevice ?? draftSelectedDevice;
  const selected = useMemo(
    () => allDevices.find((device) => device.id === selectedDevice) ?? null,
    [allDevices, selectedDevice],
  );
  const selectedCapabilities = deviceCapabilitiesById[selectedDevice] ?? null;
  const themeChannelContext = useMemo<ThemeChannelContext | null>(() => {
    const digitalCount = activeSession?.readOnly
      ? activeSession.summary?.metadata.channel_count ?? activeSession.settings.channel_count
      : selectedCapabilities?.max_channels ?? 0;
    const analogCount = activeSession?.readOnly
      ? activeSession.deviceSettings.analogChannels.length
      : analogChannelCountForCapabilities(selectedCapabilities);
    if (!digitalCount && !analogCount) return null;
    const rawModelSource = activeSession?.summary?.metadata.source_device;
    const cleanModelSource = rawModelSource ? (parseRemoteDeviceKey(rawModelSource)?.deviceId ?? rawModelSource) : "capture";
    const model = activeSession?.readOnly ? cleanModelSource
      : selectedCapabilities?.profile_model ?? selected?.profile_model ?? selected?.product
        ?? (selected ? `${selected.kind}-${selected.vid}-${selected.pid}` : "capture");
    return {
      profileId: themeChannelProfile(model, digitalCount, analogCount),
      label: selected?.label ?? activeSession?.name ?? "Capture",
      channels: [
        ...Array.from({ length: digitalCount }, (_, index) => ({ id: `D${index}`, label: activeSession?.channelLabels[index] ?? `D${index}`, enabled: activeSession ? isDigitalChannelEnabled(activeSession, index) : true })),
        ...Array.from({ length: analogCount }, (_, index) => ({ id: `A${index}`, label: activeSession?.deviceSettings.analogChannels[index]?.label ?? `A${index}`, enabled: activeSession?.deviceSettings.analogChannels[index]?.enabled ?? false })),
      ],
    };
  }, [activeSession?.readOnly, activeSession?.summary, activeSession?.settings.channel_count, activeSession?.channelLabels, activeSession?.deviceSettings.digitalChannels, activeSession?.deviceSettings.analogChannels, selected, selectedCapabilities]);

  useLayoutEffect(() => {
    const theme = themePreview?.theme ?? getUiTheme(preferences.themeId);
    const profiles = themePreview?.channelOverrides ?? themeLibrary.channelOverrides;
    setActiveUiTheme(theme, profiles[themeChannelContext?.profileId ?? ""] ?? {});
    applyUiTheme(theme);
    void syncLinuxSelectTheme().catch((error) => console.warn("Could not apply Linux select theme", error));
    setThemeRevision((revision) => revision + 1);
  }, [preferences.themeId, themePreview, themeLibrary, themeChannelContext?.profileId]);

  function saveCustomThemes(library: ThemeLibrary, themeId: string) {
    const saved = saveThemeLibrary(library);
    for (const previous of themeLibrary.themes) {
      if (!saved.themes.some((theme) => theme.id === previous.id)) unregisterUiTheme(previous.id);
    }
    setThemeLibrary(saved);
    setThemePreview(null);
    setPreferences((current) => ({ ...current, themeId }));
  }
  const capabilitiesForDevice = useCallback(
    (deviceId: string) => deviceCapabilitiesById[deviceId] ?? null,
    [deviceCapabilitiesById],
  );
  const availableAnalyzers = useMemo<AnalyzerLibraryChoice[]>(() => {
    if (isWebUsbRuntime()) return [];
    const choices: AnalyzerLibraryChoice[] = [
      ...ANALYZER_CATALOG_GROUPS.flatMap((group) =>
        group.analyzers.map((name) => ({
          name,
          backend: group.backend,
          runnerStatus: group.runnerStatus,
          source: group.label,
        })),
      ),
      ...(sigrokCatalog?.decoders ?? [])
        .filter((item) => item.id || item.name || item.longname)
        .map((item) => ({
          backend: "sigrok_native" as const,
          catalogItem: item,
          description: [sigrokCatalogDetailName(item), item.desc?.trim()]
            .filter((part, index, parts) => part && parts.indexOf(part) === index)
            .join(" - ") || null,
          name: sigrokCatalogDisplayName(item),
          runnerStatus: item.runner_status,
          disabledReason: item.runner_status === "remote_unavailable"
            ? i18n.t(item.kind === "python" ? "remote:decoderPythonHostOnly" : "remote:decoderUnavailable") : undefined,
          source: item.kind === "python" ? "Sigrok Python Decoders" : "Sigrok C Decoders",
        })),
      ...(saleaeCatalog?.decoders ?? [])
        .filter((item) => item.id || item.name || item.longname)
        .filter((item) => !["serial", "i2c", "spi", "i2s", "can", "lin", "simple_parallel"].includes(item.id ?? ""))
        .map((item) => ({
          backend: "saleae_native" as const,
          catalogItem: item,
          description: [sigrokCatalogDetailName(item), item.desc?.trim()]
            .filter((part, index, parts) => part && parts.indexOf(part) === index)
            .join(" - ") || null,
          name: sigrokCatalogDisplayName(item),
          runnerStatus: item.runner_status,
          source: "Saleae Native",
        })),
      ...(activeRemoteHostKey
        ? extensionAnalyzerChoices(remoteHlaExtensionsByHost[activeRemoteHostKey] ?? [], "Remote Extension")
        : extensionAnalyzerChoices(extensions)),
    ];
    const seen = new Set<string>();
    return choices.filter((choice) => {
      const key = analyzerCatalogChoiceKey(choice);
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  }, [activeRemoteHostKey, extensions, remoteHlaExtensionsByHost, saleaeCatalog, sigrokCatalog, t]);

  const updateSession = useCallback((sessionId: string, updater: (session: UiSession) => UiSession) => {
    setSessions((current) => {
      let changed = false;
      const next = current.map((session) => {
        if (session.id !== sessionId) return session;
        let updated = updater(session);
        if (updated.analyzers !== session.analyzers) {
          updated = { ...updated, analyzers: reconcileHlaAnalyzers(session.analyzers, updated.analyzers) };
        }
        if (updated !== session) changed = true;
        return updated;
      });
      return changed ? next : current;
    });
  }, []);

  const updateActiveSession = useCallback((updater: (session: UiSession) => UiSession) => {
    if (activeSessionId) updateSession(activeSessionId, updater);
  }, [activeSessionId, updateSession]);

  const layoutSyncSequence = useRef(new Map<string, number>());
  const receiveChannelLayout = useCallback((capture: CaptureRef, command: ChannelLayoutCommand, retry = false) => {
    const session = sessionsRef.current.find((item) => item.id === capture.session_id);
    if (!session?.workbenchSnapshot || session.busy || !sameCapture(session.workbenchSnapshot.context, capture)) return;
    if (!retry && session.channelLayoutCommand?.command.command_id === command.command_id) return;
    setActiveSessionId(session.id);
    updateSession(session.id, (current) => ({ ...current, channelLayoutCommand: { capture, command, applied: false } }));
  }, [updateSession]);

  const syncChannelLayout = useCallback(async (capture: CaptureRef, retry = false) => {
    const sequence = (layoutSyncSequence.current.get(capture.session_id) ?? 0) + 1;
    layoutSyncSequence.current.set(capture.session_id, sequence);
    try {
      const status = await readChannelLayout(capture);
      if (layoutSyncSequence.current.get(capture.session_id) !== sequence) return;
      if (status.pending) receiveChannelLayout(status.capture, status.pending, retry);
      else updateSession(capture.session_id, (current) => current.channelLayoutCommand
        && sameCapture(current.channelLayoutCommand.capture, capture)
        ? { ...current, channelLayoutCommand: undefined } : current);
    } catch { /* A capture may have been replaced/released while the read ran. */ }
  }, [receiveChannelLayout, updateSession]);

  const workbenchRefreshSequence = useRef(new Map<string, number>());
  const refreshWorkbench = useCallback(async (sessionId: string, force = false) => {
    if (!hasWorkbenchRuntime()) return;
    const sessionRemote = remoteRuntimeForSession(sessionId);
    if (!force && sessionRemote && !sessionRemote.controls(sessionId) && localScratchpadSessionsRef.current.has(sessionId)) {
      return;
    }
    const sequence = (workbenchRefreshSequence.current.get(sessionId) ?? 0) + 1;
    workbenchRefreshSequence.current.set(sessionId, sequence);
    try {
      let snapshot = await readWorkbenchSnapshot(sessionId);
      if (workbenchRefreshSequence.current.get(sessionId) !== sequence) return;
      const live = sessionsRef.current.find((session) => session.id === sessionId);
      if (!snapshot.context.analyzers_initialized && live?.analyzers.length && (!sessionRemote || (sessionRemote.connection.can_edit && sessionRemote.controls(sessionId)))) {
        await replaceWorkbenchAnalyzers(snapshot, analyzerMetadataList(live.analyzers));
        snapshot = await readWorkbenchSnapshot(sessionId);
        if (workbenchRefreshSequence.current.get(sessionId) !== sequence) return;
      }
      if (force) {
        localScratchpadSessionsRef.current.delete(sessionId);
      }
      const annotations = snapshot.annotations.filter((a) => a.kind === "channel_annotation").map(waveformAnnotationFromWorkbench);
      updateSession(sessionId, (session) => {
        const previous = session.workbenchSnapshot;
        if (!force && previous && sameCapture(previous.context, snapshot.context) && BigInt(previous.context.annotation_revision) > BigInt(snapshot.context.annotation_revision)) return session;
        if (!force && previous && sameCapture(previous.context, snapshot.context) && BigInt(previous.context.config_revision ?? "0") > BigInt(snapshot.context.config_revision ?? "0")) return session;
        const oldPresentation = previous && sameCapture(previous.context, snapshot.context) ? previous.presentation : undefined;
        const presentation = !force && oldPresentation && BigInt(oldPresentation.revision) > BigInt(snapshot.presentation?.revision ?? "0")
          ? oldPresentation : snapshot.presentation;
        let projected = session;
        if (presentation) {
          projected = applyCapturePresentation(session, snapshot.context, presentation, undefined, force);
        } else if (force) {
          const baseline = baselinePresentationRef.current.get(sessionId);
          if (baseline) {
            projected = applyCapturePresentation(session, snapshot.context, { revision: "0", value: baseline }, undefined, true);
          }
        }
        const nextSession: UiSession = {
          ...projected,
          workbenchSnapshot: { ...snapshot, presentation },
          analyzers: analyzersFromWorkbench(snapshot, force ? [] : session.analyzers),
          waveformAnnotations: annotations,
          timingMarkers: timingMarkersFromWorkbench(snapshot.annotations, force ? [] : session.timingMarkers),
        };
        if (force || !localScratchpadSessionsRef.current.has(sessionId)) {
          baselinePresentationRef.current.set(sessionId, capturePresentation(nextSession));
        }
        return nextSession;
      });
    } catch (error) {
      updateSession(sessionId, (session) => ({ ...session, message: String(error) }));
    }
  }, [remote, updateSession]);

  const pendingPresentationEdits = useRef(new Set<string>());
  const failedPresentationEdits = useRef(new Map<string, string>());
  useEffect(() => { failedPresentationEdits.current.clear(); }, [activeRemote, activeRemoteOnline]);
  useEffect(() => {
    if (!hasWorkbenchRuntime()) return;
    const timer = window.setTimeout(() => {
      for (const session of sessionsRef.current) {
        const snapshot = session.workbenchSnapshot;
        if (!snapshot?.context.finalized || !session.summary || session.busy) continue;
        const sessionRemote = remoteRuntimeForSession(session.id);
        if (sessionRemote) {
          const hostOnline = remote
            ? remoteOnline
            : (desktopRemotesRef.current.find((h) => h.runtime === sessionRemote)?.online ?? false);
          if (!sessionRemote.connection.can_edit || !hostOnline) continue;
        }
        if (sessionRemote && !sessionRemote.controls(session.id)) {
          const baseline = snapshot.presentation
            ? presentationKey(snapshot.presentation.value)
            : (() => {
                const stored = baselinePresentationRef.current.get(session.id);
                return stored ? presentationKey(stored) : undefined;
              })();
          if (baseline !== undefined && presentationKey(capturePresentation(session)) !== baseline) {
            if (!localScratchpadSessionsRef.current.has(session.id)) {
              localScratchpadSessionsRef.current.add(session.id);
              setCollabVersion((v) => v + 1);
            }
          }
          continue;
        }
        if (sessionRemote && !snapshot.presentation && !sessionRemote.owns(session.id)) continue;
        if (pendingPresentationEdits.current.has(session.id)) continue;
        const value = capturePresentation(session);
        const key = presentationKey(value);
        if (snapshot.presentation && key === presentationKey(snapshot.presentation.value)) continue;
        const attempt = `${snapshot.context.capture_id}:${snapshot.context.data_revision}:${snapshot.presentation?.revision ?? "0"}:${key}`;
        if (failedPresentationEdits.current.get(session.id) === attempt) continue;
        pendingPresentationEdits.current.add(session.id);
        void writeCapturePresentation(snapshot, value).then((presentation) => {
          failedPresentationEdits.current.delete(session.id);
          updateSession(session.id, (live) => {
            const current = live.workbenchSnapshot;
            if (!current || !sameCapture(current.context, snapshot.context)
              || BigInt(current.presentation?.revision ?? "0") > BigInt(presentation.revision)) return live;
            const next = { ...applyCapturePresentation(live, current.context, presentation, value), workbenchSnapshot: { ...current, presentation } };
            baselinePresentationRef.current.set(session.id, capturePresentation(next));
            return next;
          });
        }).catch((error) => {
          failedPresentationEdits.current.set(session.id, attempt);
          void refreshWorkbench(session.id);
          updateSession(session.id, (live) => ({ ...live, message: String(error) }));
        }).finally(() => pendingPresentationEdits.current.delete(session.id));
      }
    }, 160);
    return () => window.clearTimeout(timer);
  }, [sessions, remote, remoteOnline, collabVersion, refreshWorkbench, updateSession]);

  const pendingAnalyzerEdits = useRef(new Set<string>());
  async function changeSharedAnalyzerSettings(sessionId: string, updater: (session: UiSession) => UiSession, expected?: WorkbenchSnapshot | null) {
    const live = sessionsRef.current.find((session) => session.id === sessionId);
    if (!live) return false;
    if (editDisabledReason) {
      updateSession(sessionId, (session) => ({ ...session, message: editDisabledReason }));
      return false;
    }
    const proposed = updater(live);
    const reconciled = { ...proposed, analyzers: reconcileHlaAnalyzers(live.analyzers, proposed.analyzers) };
    const sessionRemote = remoteRuntimeForSession(sessionId);
    if (sessionRemote && !sessionRemote.controls(sessionId)) {
      localScratchpadSessionsRef.current.add(sessionId);
      setCollabVersion((v) => v + 1);
      updateSession(sessionId, () => reconciled);
      return true;
    }
    if (!hasWorkbenchRuntime() || !live.summary || live.busy) {
      updateSession(sessionId, () => reconciled);
      return true;
    }
    const snapshot = expected === undefined ? live.workbenchSnapshot : expected;
    if (!snapshot || snapshot.context.config_revision == null || !live.workbenchSnapshot || !sameCapture(snapshot.context, live.workbenchSnapshot.context)) {
      await refreshWorkbench(sessionId);
      updateSession(sessionId, (session) => ({...session, message: "Analyzer configuration changed; reopen the editor and retry."}));
      return false;
    }
    if (pendingAnalyzerEdits.current.has(sessionId)) {
      updateSession(sessionId, (session) => ({...session, message: "Another analyzer edit is being saved."}));
      return false;
    }
    pendingAnalyzerEdits.current.add(sessionId);
    try {
      const saved = await commitWorkbenchAnalyzers(snapshot, reconciled.analyzers);
      // Apply only other changed UI properties; concurrent marker/event updates
      // remain intact. Analyzer settings arrive from the authoritative snapshot.
      const patch = Object.fromEntries(Object.entries(reconciled).filter(([key, value]) => key !== "analyzers" && key !== "workbenchSnapshot"
        && value !== live[key as keyof UiSession])) as Partial<UiSession>;
      updateSession(sessionId, (session) => {
        if (session.workbenchSnapshot && !sameCapture(snapshot.context, session.workbenchSnapshot.context)) return session;
        const current = mergeAnalyzerSnapshot(session.workbenchSnapshot, saved);
        return {...session, ...patch, workbenchSnapshot: current, analyzers: analyzersFromWorkbench(current, session.analyzers)};
      });
      await refreshWorkbench(sessionId);
      return true;
    } catch (error) {
      await refreshWorkbench(sessionId);
      updateSession(sessionId, (session) => ({...session, message: String(error)}));
      return false;
    } finally {
      pendingAnalyzerEdits.current.delete(sessionId);
    }
  }

  function updateActiveSessionFromUi(updater: (session: UiSession) => UiSession) {
    const live = sessionsRef.current.find((session) => session.id === activeSessionId);
    if (!live) return;
    const next = updater(live);
    if (!sameAnalyzerSettings(live.analyzers, next.analyzers)) void changeSharedAnalyzerSettings(live.id, () => next);
    else updateSession(live.id, updater);
  }

  const receiveWorkbenchResult = useCallback((result: AnnotationResult) => {
    const sid = result.capture.session_id;
    const sessionRemote = remoteRuntimeForSession(sid);
    if (sessionRemote && !sessionRemote.controls(sid) && localScratchpadSessionsRef.current.has(sid)) {
      return;
    }
    // Repair event gaps outside React's state updater (which may run twice).
    const previous = sessionsRef.current.find((s) => s.id === sid)?.workbenchSnapshot;
    if (!previous || (sameCapture(previous.context, result.capture) && BigInt(result.annotation_revision) > BigInt(previous.context.annotation_revision) + 1n)) {
      void refreshWorkbench(sid);
      return;
    }
    updateSession(sid, (session) => {
      if (!session.workbenchSnapshot) return session;
      const snapshot = applyWorkbenchResult(session.workbenchSnapshot, result);
      if (!snapshot || snapshot === session.workbenchSnapshot) return session;
      return { ...session, workbenchSnapshot: snapshot, waveformAnnotations: snapshot.annotations.filter((a) => a.kind === "channel_annotation").map(waveformAnnotationFromWorkbench),
        timingMarkers: timingMarkersFromWorkbench(snapshot.annotations, session.timingMarkers) };
    });
  }, [remote, refreshWorkbench, updateSession]);

  const workbenchCaptureSignature = sessions.map((s) => `${s.id}:${s.summary?.metadata.captured_at ?? ""}:${s.summary?.metadata.sample_count ?? 0}:${s.busy}`).join("|");
  useEffect(() => {
    if (!hasWorkbenchRuntime()) return;
    for (const session of sessionsRef.current) {
      if (session.summary && !session.busy) void refreshWorkbench(session.id);
    }
  }, [workbenchCaptureSignature, refreshWorkbench]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const subscriptions = [
      listen<WorkbenchEvent>("workbench_event", ({ payload: event }) => {
        if (event.kind === "annotations_changed") receiveWorkbenchResult(event.result);
        if (event.kind === "reports_changed") void refreshWorkbench(event.capture.session_id);
        if (event.kind === "results_changed") void refreshWorkbench(event.capture.session_id);
        if (event.kind === "analyzers_changed" || event.kind === "presentation_changed") void refreshWorkbench(event.capture.session_id);
        if (event.kind === "channel_layout_requested") void syncChannelLayout(event.capture);
        if (event.kind === "focus_requested") {
          const session = sessionsRef.current.find((s) => s.id === event.capture.session_id);
          if (!session?.workbenchSnapshot || !sameCapture(session.workbenchSnapshot.context, event.capture)) return;
          setActiveSessionId(session.id);
          updateSession(session.id, (current) => ({ ...current, viewportStart: event.view.start_sample, viewportSamples: event.view.samples,
            hiddenDigitalChannels: current.hiddenDigitalChannels.map((hidden, channel) => event.channels.includes(channel) ? false : hidden) }));
        }
      }),
      listen("workbench_resync_required", () => {
        for (const session of sessionsRef.current) if (session.summary && !session.busy) {
          void refreshWorkbench(session.id);
          if (session.workbenchSnapshot) void syncChannelLayout(session.workbenchSnapshot.context);
        }
      }),
    ];
    return () => { void Promise.all(subscriptions).then((unlisten) => unlisten.forEach((dispose) => dispose())); };
  }, [receiveWorkbenchResult, refreshWorkbench, updateSession, receiveChannelLayout, syncChannelLayout]);

  const layoutCaptureSignature = sessions.map((session) => session.workbenchSnapshot
    ? `${session.id}:${session.workbenchSnapshot.context.capture_id}:${session.workbenchSnapshot.context.data_revision}` : "").join("|");
  useEffect(() => {
    if (!isTauriRuntime()) return;
    for (const session of sessionsRef.current) if (session.workbenchSnapshot && !session.busy) {
      void syncChannelLayout(session.workbenchSnapshot.context);
    }
  }, [layoutCaptureSignature, syncChannelLayout]);

  const queueCaptureUiUpdate = useCallback((sessionId: string, update: PendingCaptureUiUpdate) => {
    const pending = pendingCaptureUiRef.current;
    pending.set(sessionId, { ...pending.get(sessionId), ...update });
    if (captureUiFrameRef.current !== null) return;
    captureUiFrameRef.current = window.requestAnimationFrame(() => {
      captureUiFrameRef.current = null;
      const updates = new Map(pendingCaptureUiRef.current);
      pendingCaptureUiRef.current.clear();
      setSessions((current) =>
        current.map((session) => {
          const next = updates.get(session.id);
          // The publisher can deliver a last live batch after completion. It
          // must not replace the final protocol-trigger crop with full history.
          if (!next || !session.busy) return session;
          let updated = session;
          if (next.progress) {
            const indexBytes = updated.memoryUsage?.index_bytes ?? 0;
            const analyzerBytes = updated.memoryUsage?.analyzer_bytes ?? 0;
            updated = {
              ...updated,
              progress: next.progress,
              memoryUsage: {
                buffer_bytes: updated.settings.buffer_size_mb * 1024 * 1024,
                sample_bytes: next.progress.sample_memory_bytes,
                index_bytes: indexBytes,
                analyzer_bytes: analyzerBytes,
                total_bytes: next.progress.sample_memory_bytes + indexBytes + analyzerBytes,
              },
            };
          }
          if (next.memoryUsage) updated = { ...updated, memoryUsage: next.memoryUsage };
          if (next.summary) updated = applyLiveCaptureSummary(updated, next.summary);
          return updated;
        }),
      );
    });
  }, []);

  const createSession = useCallback(
    (deviceId = draftSelectedDevice, source?: UiSession) => {
      const index = sessionCounter.current;
      sessionCounter.current += 1;
      const parsedDev = parseRemoteDeviceKey(deviceId);
      const id = remote
        ? `remote-${remoteId()}`
        : parsedDev
          ? remoteSessionKey(parsedDev.hostId, `remote-${remoteId()}`)
          : `session-${Date.now()}-${index}`;
      const session = makeSession(id, `Session ${index}`, deviceId, source);
      setSessions((current) => [...current, session]);
      setActiveSessionId(session.id);
      return session;
    },
    [draftSelectedDevice, remote],
  );

  const attachRemoteHostSync = useCallback((
    targetRemote: RemoteRuntime,
    options: { isStandalone: boolean; focusFirstOnInitialSync?: boolean },
  ) => {
    let disposed = false;
    let running = false;
    let requested = false;
    let didInitialFocus = false;
    const known = new Map<string, CaptureRef>();
    async function sync() {
      if (disposed) return;
      requested = true;
      if (running) return;
      running = true;
      try {
        while (requested && !disposed) {
          requested = false;
          const listing = await targetRemote.list();
          if (disposed) return;
          const visible = listing.sessions.filter((record) =>
            !dismissedRemoteSessions.current.has(record.id) && Number.isSafeInteger(record.metadata.sample_count));
          const ids = new Set(visible.map((record) => record.id));
          const removed = new Set([...known.keys()].filter((id) => !ids.has(id)));
          const stopped = new Map<string, string>();
          if (captureSessionRef.current) removed.delete(captureSessionRef.current);
          for (const job of listing.captures) {
            if (job.owned && job.state !== "running" && !job.summary && removed.delete(job.session_id)) {
              stopped.set(job.session_id, job.state === "cancelled" ? statusT("captureStoppedEmpty") : job.error ?? "");
            }
          }
          const previous = new Map(known);
          known.clear();
          for (const record of visible) known.set(record.id, record.capture);
          setSessions((current) => {
            const sessions = current.filter((session) => !removed.has(session.id)).map((session) => {
              const message = stopped.get(session.id);
              return message === undefined ? session : clearCapture(session, message);
            });
            for (const record of visible) {
              const index = sessions.findIndex((session) => session.id === record.id);
              const existing = sessions[index];
              if (existing && captureSessionRef.current === record.id) continue;
              if (!existing && targetRemote.hasImportInFlight() && record.owned) continue;
              const job = listing.captures.find((item) => item.session_id === record.id);
              const busy = !record.finalized || job?.state === "running";
              const summary = job?.summary?.metadata.sample_count === record.metadata.sample_count && job.summary.metadata.captured_at === record.metadata.captured_at
                ? job.summary : { metadata: record.metadata, bytes: record.bytes };
              const was = previous.get(record.id);
              const same = was?.capture_id === record.capture.capture_id;
              const isImported = record.imported === true || (record.imported === undefined && !job && (!existing || existing.readOnly));
              const nextReadOnly = !record.owned || !targetRemote.connection.can_capture || isImported;
              if (existing && same && existing.busy === busy && existing.readOnly === nextReadOnly &&
                existing.summary?.metadata.sample_count === summary.metadata.sample_count &&
                existing.summary.metadata.trigger?.sample_index === summary.metadata.trigger?.sample_index) continue;
              const defaultDeviceId = record.metadata.source_device
                ? targetRemote.toUiDeviceId(record.metadata.source_device)
                : targetRemote.toUiDeviceId(DEFAULT_DEVICE_ID);
              const hostDevices = remote
                ? devices
                : (desktopRemotesRef.current.find((h) => h.runtime === targetRemote)?.devices ?? []);
              const matchedDeviceLabel = hostDevices.find((d) => d.id === defaultDeviceId)?.label;
              const rawSourceDevice = record.metadata.source_device
                ? (parseRemoteDeviceKey(record.metadata.source_device)?.deviceId ?? record.metadata.source_device)
                : "";
              const title = matchedDeviceLabel || rawSourceDevice || targetRemote.toWireSessionId(record.id);
              const session = existing ?? makeSession(record.id, title, defaultDeviceId);
              if (!existing && job?.owned && job.settings && job.settings.device_id === defaultDeviceId) {
                session.settings = job.settings;
                session.deviceSettings = deviceSettingsForCapture(job.settings);
              }
              let next = applyLiveCaptureSummary(session, summary);
              if (summary.metadata.trigger) next = applyCaptureTrigger(next, summary.metadata.trigger);
              if (!existing || !same) next = { ...next, ...initialCaptureViewport(summary), workbenchSnapshot: null, tile: null };
              if (existing?.busy && !busy) {
                next = { ...next, ...completedCaptureViewport(session, summary, preferencesRef.current.panToTrigger) };
              }
              next = { ...next, busy, readOnly: nextReadOnly,
                message: job?.error ?? statusT(busy ? "capturing" : "captureComplete") };
              if (existing) sessions[index] = next;
              else sessions.push(next);
            }
            return sessions.length === current.length && sessions.every((session, index) => session === current[index]) ? current : sessions;
          });
          for (const record of visible) {
            if (targetRemote.controls(record.id)) controlledSessionsRef.current.add(record.id);
            else controlledSessionsRef.current.delete(record.id);
          }
          setCollabVersion((v) => v + 1);
          if (options.isStandalone) {
            setActiveSessionId((current) => current && !removed.has(current) ? current : visible[0]?.id ?? null);
          } else {
            setActiveSessionId((current) => {
              if (current && removed.has(current)) {
                return visible[0]?.id ?? sessionsRef.current.find((s) => !removed.has(s.id))?.id ?? null;
              }
              if (!didInitialFocus && options.focusFirstOnInitialSync && visible[0]) {
                didInitialFocus = true;
                return visible[0].id;
              }
              return current;
            });
          }
        }
      } catch (error) {
        if (!disposed) setStartupMessage(String(error));
      } finally {
        running = false;
      }
    }
    const unlisten = targetRemote.subscribe((event) => {
      if (event.kind === "workbench_event") {
        const notice = event.event;
        if (notice.kind === "annotations_changed") receiveWorkbenchResult(notice.result);
        if (notice.kind === "analyzers_changed" || notice.kind === "reports_changed" || notice.kind === "results_changed" || notice.kind === "presentation_changed") {
          void refreshWorkbench(notice.capture.session_id);
        }
        if (notice.kind === "session_released") void sync();
      } else if (event.kind === "session_control_changed") {
        const wasController = controlledSessionsRef.current.has(event.session_id);
        const isNowController = event.controller?.id === targetRemote.connection.client.id;
        if (isNowController) controlledSessionsRef.current.add(event.session_id);
        else controlledSessionsRef.current.delete(event.session_id);
        setCollabVersion((v) => v + 1);
        if (!wasController && isNowController) {
          // Option A: align unconditionally to shared snapshot on control handoff.
          localScratchpadSessionsRef.current.delete(event.session_id);
          failedPresentationEdits.current.delete(event.session_id);
          setCollabNotice(i18n.t("remote:collabControlGranted"));
          void refreshWorkbench(event.session_id, true);
        }
        void sync();
      } else if (event.kind === "control_requested" || event.kind === "clients_changed") {
        setCollabVersion((v) => v + 1);
        void sync();
      } else if (event.kind === "control_request_denied") {
        setCollabVersion((v) => v + 1);
        if (event.requester_id === targetRemote.connection.client.id) {
          setCollabNotice(i18n.t("remote:collabControlDenied", { name: event.controller_name }));
        }
      } else if (event.kind === "capture_progress") {
        if (event.session_id !== captureSessionRef.current) {
          queueCaptureUiUpdate(event.session_id, { progress: event.progress, memoryUsage: event.usage });
        } else if (event.usage) {
          queueCaptureUiUpdate(event.session_id, { memoryUsage: event.usage });
        }
      } else if (event.kind === "resync_required") {
        void sync();
        for (const session of sessionsRef.current) {
          if (session.summary && !session.busy && remoteRuntimeForSession(session.id) === targetRemote) {
            void refreshWorkbench(session.id);
          }
        }
      } else if (["capture_started", "capture_finished", "capture_imported", "capture_updated", "capture_closed", "capture_changed"].includes(event.kind)) {
        if (event.kind === "capture_started") pendingCaptureUiRef.current.delete(event.session_id);
        if (event.kind !== "capture_updated" || event.update?.session_id !== captureSessionRef.current) void sync();
      }
    });
    void sync();
    return () => { disposed = true; unlisten(); };
  }, [receiveWorkbenchResult, refreshWorkbench, queueCaptureUiUpdate, statusT]);

  useEffect(() => {
    if (!remote) return;
    return attachRemoteHostSync(remote, { isStandalone: true });
  }, [remote, attachRemoteHostSync]);

  const handleDisconnectDesktopRemote = useCallback((hostId: string) => {
    const entry = desktopRemotesRef.current.find((host) => host.hostId === hostId);
    if (!entry) return;
    const cleanup = desktopRemoteCleanupsRef.current.get(hostId);
    desktopRemoteCleanupsRef.current.delete(hostId);
    cleanup?.();
    void entry.runtime.request("/logout", {}).catch(() => undefined).finally(() => {
      entry.runtime.dispose();
    });
    setDesktopRemotes((current) => current.filter((host) => host.hostId !== hostId));
    setRemoteHlaExtensionsByHost((current) => {
      if (!(hostId in current)) return current;
      const next = { ...current };
      delete next[hostId];
      return next;
    });
    setSessions((current) => {
      const remaining = current.filter((session) => parseRemoteSessionKey(session.id)?.hostId !== hostId);
      setActiveSessionId((activeId) => {
        if (activeId && parseRemoteSessionKey(activeId)?.hostId === hostId) {
          return remaining[0]?.id ?? null;
        }
        return activeId;
      });
      return remaining;
    });
    setCollabVersion((v) => v + 1);
  }, []);

  const handleConnectDesktopRemote = useCallback((runtime: RemoteRuntime) => {
    const hostId = runtime.hostId;
    const origin = runtime.origin;
    const hostLabel = runtime.hostLabel;
    if (!hostId || !origin || !hostLabel) return;
    setDesktopRemotes((current) => [
      ...current.filter((item) => item.hostId !== hostId),
      { hostId, origin, hostLabel, runtime, online: true, devices: [] },
    ]);
    void runtime.devices()
      .then((hostDevices) => {
        setDesktopRemotes((current) =>
          current.map((item) => (item.hostId === hostId ? { ...item, devices: hostDevices } : item)),
        );
      })
      .catch(() => undefined);

    const stopSync = attachRemoteHostSync(runtime, {
      isStandalone: false,
      focusFirstOnInitialSync: true,
    });
    void runtime.poll(
      (online) => {
        setDesktopRemotes((current) =>
          current.map((item) => (item.hostId === hostId && item.online !== online ? { ...item, online } : item)),
        );
      },
      () => {
        setCollabNotice(`${hostLabel}: ${i18n.t("remote:authorizationEnded")}`);
        handleDisconnectDesktopRemote(hostId);
      },
    );
    desktopRemoteCleanupsRef.current.set(hostId, stopSync);
  }, [attachRemoteHostSync, handleDisconnectDesktopRemote]);

  useEffect(() => {
    return () => {
      for (const cleanup of desktopRemoteCleanupsRef.current.values()) cleanup();
      desktopRemoteCleanupsRef.current.clear();
      for (const host of desktopRemotesRef.current) host.runtime.dispose();
    };
  }, []);

  const refreshDevices = useCallback(async () => {
    try {
      const next = await listDevices();
      setDevices(next);
      setDraftSelectedDevice((current) => (next.some((device) => device.id === current) ? current : next[0]?.id ?? current));
      setStartupMessage(`${next.length} device source${next.length === 1 ? "" : "s"}`);

      if (!remote && desktopRemotesRef.current.length > 0) {
        for (const host of desktopRemotesRef.current) {
          void host.runtime.devices()
            .then((hostDevices) => {
              setDesktopRemotes((current) =>
                current.map((item) => (item.hostId === host.hostId ? { ...item, devices: hostDevices } : item)),
              );
            })
            .catch(() => undefined);
        }
      }

      const physicalDevices = next.filter(
        (device) =>
          device.kind === "Usb" &&
          device.ready &&
          (!remote || remote.connection.can_capture) &&
          !preparingDeviceIdsRef.current.has(device.id),
      );
      if (physicalDevices.length > 0) {
        physicalDevices.forEach((device) => preparingDeviceIdsRef.current.add(device.id));
        setStartupMessage(
          `${next.length} device source${next.length === 1 ? "" : "s"}; preparing FPGA in background`,
        );
        void Promise.allSettled(physicalDevices.map((device) => prepareDevice(device.id))).then((results) => {
          physicalDevices.forEach((device) => preparingDeviceIdsRef.current.delete(device.id));
          const failure = results.find(
            (result): result is PromiseRejectedResult => result.status === "rejected",
          );
          if (failure) {
            setStartupMessage(`FPGA preparation failed: ${String(failure.reason)}`);
          } else {
            setStartupMessage(
              `${next.length} device source${next.length === 1 ? "" : "s"}; FPGA ready`,
            );
          }
        });
      }
    } catch (error) {
      setStartupMessage(String(error));
    }
  }, [remote]);

  useEffect(() => {
    refreshDevices();
  }, [refreshDevices]);

  useEffect(() => {
    let cancelled = false;
    void sigrokDecoderCatalog()
      .then((catalog) => {
        if (cancelled) return;
        setSigrokCatalog(catalog);
        const total = catalog.decoders.length;
        setStartupMessage(
          (current) =>
            current === i18n.t("status:ready")
              ? total > 0
                ? i18n.t("status:sigrokLoaded", { count: total })
                : i18n.t("status:sigrokCatalogEmpty")
              : current,
        );
      })
      .catch((error) => {
        if (!cancelled) setStartupMessage(`Sigrok catalog: ${String(error)}`);
      });
    return () => {
      cancelled = true;
    };
  }, [activeRemote]);

  useEffect(() => {
    let cancelled = false;
    void saleaeDecoderCatalog()
      .then((catalog) => {
        if (!cancelled) setSaleaeCatalog(catalog);
      })
      .catch((error) => {
        if (!cancelled) setStartupMessage(`Saleae catalog: ${String(error)}`);
      });
    return () => {
      cancelled = true;
    };
  }, [activeRemote]);

  useEffect(() => {
    if (!activeRemote || !activeRemoteHostKey) return;
    let cancelled = false;
    void activeRemote.hlaExtensions()
      .then((packages) => {
        if (cancelled) return;
        const remoteRecords = packages.map(extensionRecordFromPackage);
        setRemoteHlaExtensionsByHost((current) => ({
          ...current,
          [activeRemoteHostKey]: remoteRecords,
        }));
      })
      .catch((error) => {
        if (!cancelled) setStartupMessage(`HLA extensions: ${String(error)}`);
      });
    return () => {
      cancelled = true;
    };
  }, [activeRemote, activeRemoteHostKey]);

  useEffect(() => {
    let cancelled = false;
    void deviceCapabilities(selectedDevice)
      .then((capabilities) => {
        if (cancelled) return;
        setDeviceCapabilityErrorsById((current) => {
          const next = { ...current };
          delete next[selectedDevice];
          delete next[capabilities.device_id];
          return next;
        });
        setDeviceCapabilitiesById((current) => ({
          ...current,
          [selectedDevice]: capabilities,
          [capabilities.device_id]: capabilities,
        }));
      })
      .catch((error) => {
        if (cancelled) return;
        setDeviceCapabilityErrorsById((current) => ({ ...current, [selectedDevice]: String(error) }));
        setDeviceCapabilitiesById((current) => {
          const next = { ...current };
          delete next[selectedDevice];
          return next;
        });
        setStartupMessage(`Capabilities: ${String(error)}`);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedDevice, allDevices, selected?.logic_mode, selected?.pid, selected?.usb_speed, selected?.vid]);

  useEffect(() => {
    if (!activeSession || activeSession.readOnly || !selectedCapabilities) return;
    updateSession(activeSession.id, (session) => {
      if (session.selectedDevice !== selectedDevice) return session;
      const nextSettings = clampCaptureSettingsToCapabilities(session.settings, selectedCapabilities);
      const analogChannels = analogChannelsForDevice(
        selectedDevice, session.deviceSettings.analogChannels, true, selectedCapabilities,
      );
      const analogRates = analogSampleRateOptionsForCapabilities(selectedCapabilities);
      const analogSampleRateHz = analogRates.length
        ? nearestSampleRate(analogRates, session.deviceSettings.analogSampleRateHz)
        : 0;
      const channelCountChanged = nextSettings.channel_count !== session.settings.channel_count;
      const digitalChannels = session.deviceSettings.digitalChannels.map(
        (enabled, index) => enabled && index < nextSettings.channel_count,
      );
      if (
        nextSettings.sample_rate_hz === session.settings.sample_rate_hz &&
        !channelCountChanged &&
        analogChannels.length === session.deviceSettings.analogChannels.length &&
        analogSampleRateHz === session.deviceSettings.analogSampleRateHz &&
        digitalChannels.every((enabled, index) => enabled === session.deviceSettings.digitalChannels[index])
      ) return session;
      return {
        ...session,
        channelLabels: channelCountChanged
          ? channelLabelsForCount(nextSettings.channel_count, session.channelLabels)
          : session.channelLabels,
        deviceSettings: {
          ...session.deviceSettings,
          analogChannels,
          analogSampleRateHz,
          digitalChannels,
          triggerChannel: Math.min(session.deviceSettings.triggerChannel, Math.max(0, nextSettings.channel_count - 1)),
        },
        settings: {
          ...nextSettings,
          enabled_channels: enabledChannelIndexes(digitalChannels, nextSettings.channel_count),
        },
      };
    });
  }, [activeSession?.id, selectedCapabilities, selectedDevice, updateSession]);

  useEffect(() => {
    function handlePointerDown(event: PointerEvent) {
      if (!footerRef.current?.contains(event.target as Node)) {
        setFooterPopover(null);
      }
      if (!channelContextMenuRef.current?.contains(event.target as Node)) {
        setChannelContextMenu(null);
      }
    }

    document.addEventListener("pointerdown", handlePointerDown);
    return () => document.removeEventListener("pointerdown", handlePointerDown);
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const subscriptions = [
      listen<McpCaptureStartedEvent>("mcp_capture_started", (event) => {
        const { session_id: sessionId, settings, analyzers } = event.payload;
        if (mcpCaptureSessionsRef.current.has(sessionId)) return;
        mcpCaptureSessionsRef.current.add(sessionId);
        captureSessionRef.current = sessionId;
        const device = devicesRef.current.find((item) => item.id === settings.device_id);
        const deviceName = device?.product?.trim() || device?.label || settings.device_id;
        const session = makeSession(sessionId, `${i18n.t("advanced:mcpCaptureTab")} · ${deviceName}`, settings.device_id);
        session.settings = settings;
        session.busy = true;
        session.message = i18n.t("advanced:mcpCaptureStarted");
        session.analyzers = mcpCaptureAnalyzers(sessionId, analyzers);
        session.channelLabels = channelLabelsForCount(settings.channel_count);
        session.deviceSettings = deviceSettingsForCapture(settings);
        setSessions((current) => current.some((item) => item.id === sessionId) ? current : [...current, session]);
        setActiveSessionId(sessionId);
        setDraftSelectedDevice(settings.device_id);
      }).catch(() => () => {}),
      listen<McpCaptureFinishedEvent>("mcp_capture_finished", (event) => {
        const { session_id: sessionId, summary, error } = event.payload;
        if (!mcpCaptureSessionsRef.current.has(sessionId)) return;
        pendingCaptureUiRef.current.delete(sessionId);
        updateSession(sessionId, (session) => {
          if (!summary) return { ...session, busy: false, readOnly: true, message: error ?? i18n.t("advanced:mcpCaptureFinished") };
          let completed = applyLiveCaptureSummary(session, summary);
          if (summary.metadata.trigger) completed = applyCaptureTrigger(completed, summary.metadata.trigger);
          return {
            ...completed,
            ...completedCaptureViewport(session, summary, preferencesRef.current.panToTrigger),
            busy: false,
            readOnly: true,
            tile: null,
            cursorState: { ...defaultCursorState(summary.metadata.sample_count, summary.metadata.channel_count), visible: session.cursorState.visible },
            message: error ?? (summary.protocol_trigger
              ? i18n.t(`analyzers:protocolTriggerResult.${summary.protocol_trigger.status}`) +
                (summary.protocol_trigger.trigger_sample !== null && !summary.protocol_trigger.pre_trigger_complete
                  ? ` ${i18n.t("analyzers:protocolTriggerShortPre")}` : "")
              : i18n.t("advanced:mcpCaptureFinished")),
          };
        });
        if (captureSessionRef.current === sessionId) captureSessionRef.current = null;
      }).catch(() => () => {}),
      listen<{ session_id: string }>("mcp_capture_released", (event) => {
        const sessionId = event.payload.session_id;
        if (!mcpCaptureSessionsRef.current.delete(sessionId)) return;
        pendingCaptureUiRef.current.delete(sessionId);
        const remaining = sessionsRef.current.filter((session) => session.id !== sessionId);
        setSessions((current) => current.filter((session) => session.id !== sessionId));
        setActiveSessionId((current) => current === sessionId ? remaining[remaining.length - 1]?.id ?? null : current);
        if (captureSessionRef.current === sessionId) captureSessionRef.current = null;
      }).catch(() => () => {}),
      listen<CaptureProgress>("capture_progress", (event) => {
        const targetId = captureSessionRef.current;
        if (!targetId) return;
        queueCaptureUiUpdate(targetId, { progress: event.payload });
      }).catch(() => () => {}),
      listen<CaptureMemoryUpdatedEvent>("capture_memory_updated", (event) => {
        const { session_id: sessionId, usage } = event.payload;
        queueCaptureUiUpdate(sessionId, { memoryUsage: usage });
      }).catch(() => () => {}),
      listen<CaptureUpdatedEvent>("capture_updated", (event) => {
        const { session_id: sessionId, summary } = event.payload;
        queueCaptureUiUpdate(sessionId, { summary });
      }).catch(() => () => {}),
      listen<CaptureTriggeredEvent>("capture_triggered", (event) => {
        const { session_id: sessionId, trigger } = event.payload;
        // Live notifications use the original acquisition coordinates. Once
        // finalized, the summary owns the trigger's cropped coordinates.
        updateSession(sessionId, (session) => session.busy ? applyCaptureTrigger(session, trigger) : session);
      }).catch(() => () => {}),
      listen<CaptureSummary>("capture_completed", (event) => {
        const targetId = captureSessionRef.current;
        if (!targetId) return;
        pendingCaptureUiRef.current.delete(targetId);
        updateSession(targetId, (session) => {
          const syncedSession = syncSessionWithEffectiveCaptureMetadata(session, event.payload);
          const initialViewport = completedCaptureViewport(
            session,
            event.payload,
            preferencesRef.current.panToTrigger,
          );
          return {
            ...syncedSession,
            rangePlacement: null,
            timingMarkerPlacement: null,
            summary: summaryWithLabels(event.payload, syncedSession.channelLabels),
            ...initialViewport,
            cursorState: {
              ...defaultCursorState(event.payload.metadata.sample_count, event.payload.metadata.channel_count),
              visible: syncedSession.cursorState.visible,
            },
            analyzers: syncedSession.analyzers.map((analyzer) => ({
              ...analyzer,
              protocolBubbles: [],
              decodedFrameCount: 0,
              decodedFrames: [],
              decodedFramesComplete: false,
              decodedDecodeSignature: null,
              previousFrame: null,
              nextFrame: null,
              renderedTracks: [],
              renderedViewport: null,
              renderedDecodeSignature: null,
              renderBusy: false,
              renderProgress: 0,
              decodeBusy: false,
              decodeProgress: 0,
              highlightedFrameIndex: null,
            })),
            message: captureCompletionMessage(event.payload),
          };
        });
      }).catch(() => () => {}),
      listen<string>("capture_failed", (event) => {
        const targetId = captureSessionRef.current ?? activeSessionIdRef.current;
        if (!targetId) {
          setStartupMessage(event.payload);
          return;
        }
        pendingCaptureUiRef.current.delete(targetId);
        updateSession(targetId, (session) => ({ ...session, busy: false, message: event.payload }));
      }).catch(() => () => {}),
      listen<DiagnosticEvent>("usb_diagnostic", (event) => {
        const targetId = captureSessionRef.current ?? activeSessionIdRef.current;
        if (!targetId) return;
        updateSession(targetId, (session) => ({
          ...session,
          diagnostics: [...session.diagnostics.slice(-80), event.payload],
          message: `${event.payload.phase}: ${event.payload.message}`,
        }));
      }).catch(() => () => {}),
    ];
    return () => {
      if (captureUiFrameRef.current !== null) {
        window.cancelAnimationFrame(captureUiFrameRef.current);
        captureUiFrameRef.current = null;
      }
      pendingCaptureUiRef.current.clear();
      void Promise.all(subscriptions).then((unlisten) => unlisten.forEach((dispose) => dispose()));
    };
  }, [queueCaptureUiUpdate, updateSession]);

  const channelLabels = useMemo(
    () => {
      if (!activeSession) return channelLabelsForCount(16);
      return channelLabelsForCount(captureChannelLimit(activeSession), activeSession.channelLabels);
    },
    [
      activeSession?.channelLabels,
      activeSession?.deviceSettings.digitalChannels,
      activeSession?.hiddenDigitalChannels,
      activeSession?.settings.channel_count,
      activeSession?.summary?.metadata.channel_count,
    ],
  );
  const visibleChannelIndexes = useMemo(
    () => (activeSession ? visibleDigitalChannelIndexes(activeSession).filter((index) =>
      activeSession.summary || index < maxChannelsForCapabilities(selectedCapabilities, activeSession.settings.mode),
    ) : []),
    [
      activeSession?.channelOrder,
      activeSession?.deviceSettings.digitalChannels,
      activeSession?.hiddenDigitalChannels,
      activeSession?.settings.channel_count,
      activeSession?.summary?.metadata.channel_count,
      activeSession?.settings.mode,
      selectedCapabilities,
    ],
  );
  const visibleChannelSignature = visibleChannelIndexes.join(",");
  // The frame loop re-reads these on every frame, so it must not close over a
  // render-scoped value: a channel visibility change would otherwise be frozen
  // into the loop for as long as the session lives.
  const visibleChannelIndexesRef = useRef(visibleChannelIndexes);
  visibleChannelIndexesRef.current = visibleChannelIndexes;
  const graphAnalyzerDecodeSignature =
    activeSession?.analyzers
      .map((analyzer) => `${analyzer.id}:${getAnalyzerDecodeSignature(analyzer, activeSession?.analyzers)}:${analyzer.displayRadix}`)
      .join("|") ?? "";
  const visibleChannelLabels = useMemo(
    () => visibleChannelIndexes.map((channelIndex) => channelLabels[channelIndex] ?? `D${channelIndex}`),
    [channelLabels, visibleChannelIndexes],
  );
  const activePendingChannelTrim =
    pendingChannelTrim?.sessionId === activeSession?.id ? pendingChannelTrim : null;
  const contextMenuChannelRows = useMemo(
    () => {
      if (!activeSession) return [];
      const count = Math.max(32, captureChannelLimit(activeSession), activeSession.channelLabels.length);
      const labels = channelLabelsForCount(count, activeSession.channelLabels);
      return channelOrderForCount(count, activeSession.channelOrder)
        .filter((index) => isDigitalChannelEnabled(activeSession, index))
        .map((index) => ({
          index,
          isHidden: activeSession.hiddenDigitalChannels[index] ?? false,
          isSelectable: true,
          label: labels[index] ?? `D${index}`,
        }));
    },
    [activeSession],
  );
  const visibleAnalyzerInsets = useMemo(
    () => activeSession
      ? visibleChannelIndexes.map((channelIndex) => analyzerStripInsetForChannel(activeSession.analyzers, channelIndex))
      : [],
    [activeSession?.analyzers, graphAnalyzerDecodeSignature, visibleChannelSignature],
  );
  const visibleAnalogChannelEntries = useMemo(
    () => (activeSession && (!activeSession.readOnly || (activeRemote && activeSession.workbenchSnapshot?.presentation))
      ? enabledAnalogChannels(activeSession.deviceSettings.analogChannels.slice(
          0, analogChannelCountForCapabilities(selectedCapabilities),
        ))
      : []),
    [activeSession?.deviceSettings.analogChannels, activeSession?.readOnly, activeSession?.workbenchSnapshot?.presentation, activeRemote, selectedCapabilities],
  );
  const fittedRowHeights = useMemo(() => fitChannelRowsToViewport(graphViewportHeight, [
    ...visibleChannelIndexes.map((_, index) => ({
      minHeight: SALEAE_DIGITAL_ROW_V2_MIN_HEIGHT_PX,
      maxHeight: Math.max(SALEAE_DIGITAL_ROW_AUTOSIZE_MAX_PX, graphViewportHeight * SALEAE_DIGITAL_ROW_AUTOSIZE_MAX_PERCENT),
      topInset: visibleAnalyzerInsets[index] ?? 0,
    })),
    ...visibleAnalogChannelEntries.map(() => ({ minHeight: ANALOG_ROW_MIN_HEIGHT_PX })),
  ]), [graphViewportHeight, visibleChannelSignature, visibleAnalyzerInsets, visibleAnalogChannelEntries]);
  const visibleChannelHeights = useMemo(() => activeSession
    ? activeSession.manualChannelLayout
      ? fitSaleaeDigitalRowsToViewport({ availableHeight: graphViewportHeight, channelIndexes: visibleChannelIndexes,
          storedHeights: activeSession.channelHeights, manualLayout: true })
      : fittedRowHeights.slice(0, visibleChannelIndexes.length)
    : [], [activeSession?.channelHeights, activeSession?.manualChannelLayout, graphViewportHeight,
      visibleChannelSignature, fittedRowHeights]);
  const visibleOuterRowHeights = useMemo(
    () => visibleChannelHeights.map((height, index) => height + (visibleAnalyzerInsets[index] ?? 0)),
    [visibleAnalyzerInsets, visibleChannelHeights],
  );
  const visibleAnalogRowHeights = useMemo(
    () => activeSession?.manualChannelLayout
      ? visibleAnalogChannelEntries.map(({ settings }) => settings.height)
      : fittedRowHeights.slice(visibleChannelIndexes.length),
    [activeSession?.manualChannelLayout, visibleAnalogChannelEntries, fittedRowHeights, visibleChannelSignature],
  );
  const allVisibleRowHeights = useMemo(
    () => [...visibleOuterRowHeights, ...visibleAnalogRowHeights],
    [visibleAnalogRowHeights, visibleOuterRowHeights],
  );
  const visibleChannelLayouts = useMemo(
    () => getSaleaeGraphChannelLayout(visibleOuterRowHeights, visibleChannelIndexes.length),
    [visibleOuterRowHeights, visibleChannelIndexes.length],
  );
  const visibleAnalogLayouts = useMemo(
    () =>
      getSaleaeGraphChannelLayout(allVisibleRowHeights, allVisibleRowHeights.length).slice(
        visibleOuterRowHeights.length,
      ),
    [allVisibleRowHeights, visibleOuterRowHeights.length],
  );
  const visibleTile = useMemo(
    () => tileForVisibleChannels(activeSession?.tile ?? null, visibleChannelIndexes, channelLabels),
    [activeSession?.tile, channelLabels, visibleChannelIndexes],
  );
  const graphContentHeight = Math.max(graphViewportHeight, saleaeChannelContentHeight(allVisibleRowHeights));

  useEffect(() => {
    const pending = activeSession?.channelLayoutCommand;
    if (!activeSession || !pending || pending.applied || activeSession.busy || graphViewportHeight <= 0) return;
    if (!activeSession.workbenchSnapshot) return;
    if (!sameCapture(activeSession.workbenchSnapshot.context, pending.capture)) {
      updateSession(activeSession.id, (current) => ({ ...current, channelLayoutCommand: undefined }));
      return;
    }
    const action = pending.command.action;
    if (action.mode === "fit" && graphScrollerRef.current) graphScrollerRef.current.scrollTop = 0;
    const frozen = freezeVisibleRowHeights(activeSession);
    if (action.mode === "manual") {
      for (const row of action.rows) frozen.channelHeights[row.channel] = row.height_px;
    }
    updateSession(activeSession.id, (current) => current.busy || !current.workbenchSnapshot
      || !sameCapture(current.workbenchSnapshot.context, pending.capture)
      || current.channelLayoutCommand?.command.command_id !== pending.command.command_id ? current : ({ ...current,
      ...(action.mode === "manual" ? frozen : {}),
      manualChannelLayout: action.mode === "manual",
      graphScrollTop: action.mode === "fit" ? 0 : current.graphScrollTop,
      channelLayoutCommand: { ...pending, applied: true },
    }));
  }, [activeSession?.id, activeSession?.busy, activeSession?.channelLayoutCommand, graphViewportHeight,
    visibleChannelHeights, visibleAnalogRowHeights, updateSession]);

  // Measure after React has committed the new row sizes. A pending request is
  // acknowledged only with actual DOM geometry, never on receiving the event.
  useEffect(() => {
    if (!isTauriRuntime() || !activeSession?.workbenchSnapshot || activeSession.busy || graphViewportHeight <= 0) return;
    const session = activeSession;
    const capture = session.workbenchSnapshot!.context;
    const pending = session.channelLayoutCommand && sameCapture(session.channelLayoutCommand.capture, capture)
      ? session.channelLayoutCommand : undefined;
    if (pending && !pending.applied) return;
    let disposed = false;
    let timer: ReturnType<typeof setTimeout>;
    const measure = async () => {
      const scroller = graphScrollerRef.current;
      if (disposed || !scroller || activeSessionIdRef.current !== session.id) return;
      const elements = [...scroller.querySelectorAll<HTMLElement>(".channelDragItem[data-channel-index]")];
      if (visibleChannelIndexes.some((channel) => !elements.some((element) => Number(element.dataset.channelIndex) === channel))) {
        // Background WKWebView may postpone the droppable's first paint.
        timer = setTimeout(() => void measure(), 500);
        return;
      }
      const channels = capture.enabled_channels.length ? capture.enabled_channels
        : Array.from({ length: capture.channel_count }, (_, index) => index);
      const layout: ChannelLayout = {
        automatic: !session.manualChannelLayout,
        viewport_height_px: scroller.clientHeight,
        content_height_px: scroller.scrollHeight,
        scroll_top_px: Math.max(0, Math.min(scroller.scrollTop, scroller.scrollHeight - scroller.clientHeight)),
        rows: channels.map((channel) => {
          const index = visibleChannelIndexes.indexOf(channel);
          const inset = analyzerStripInsetForChannel(session.analyzers, channel);
          const element = elements.find((row) => Number(row.dataset.channelIndex) === channel);
          return { channel, visible: index >= 0,
            height_px: index >= 0 && element ? element.getBoundingClientRect().height - inset
              : session.channelHeights[channel] ?? SALEAE_DEFAULT_DIGITAL_ROW_HEIGHT_PX,
            top_inset_px: inset };
        }),
      };
      const syncSequence = layoutSyncSequence.current.get(session.id) ?? 0;
      try {
        const status = await reportChannelLayout(capture, layout,
          pending && sameCapture(pending.capture, capture) ? pending.command.command_id : undefined);
        if (disposed || (layoutSyncSequence.current.get(session.id) ?? 0) !== syncSequence) return;
        layoutSyncSequence.current.set(session.id, (layoutSyncSequence.current.get(session.id) ?? 0) + 1);
        if (status.pending && status.pending.command_id !== pending?.command.command_id) receiveChannelLayout(capture, status.pending);
        else if (pending && status.last_applied_command_id === pending.command.command_id) {
          updateSession(session.id, (current) => current.channelLayoutCommand?.command.command_id === pending.command.command_id
            ? { ...current, channelLayoutCommand: undefined } : current);
        }
      } catch {
        // A superseding request or replaced capture invalidates an old ack.
        if (!disposed) void syncChannelLayout(capture, true);
      }
    };
    timer = setTimeout(() => void measure(), 100);
    return () => { disposed = true; clearTimeout(timer); };
  }, [activeSession?.id, activeSession?.busy, activeSession?.workbenchSnapshot?.context.capture_id,
    activeSession?.workbenchSnapshot?.context.data_revision, activeSession?.channelLayoutCommand,
    activeSession?.channelHeights, activeSession?.manualChannelLayout, activeSession?.graphScrollTop,
    graphViewportHeight, graphContentHeight, visibleChannelSignature, visibleAnalyzerInsets,
    receiveChannelLayout, syncChannelLayout, updateSession]);

  const totalSamples = activeSession?.summary?.metadata.sample_count ?? 0;
  const progressPercent =
    activeSession?.settings.mode === "Stream" && activeSession.memoryUsage && activeSession.memoryUsage.buffer_bytes > 0
      ? Math.min(100, (activeSession.memoryUsage.total_bytes / activeSession.memoryUsage.buffer_bytes) * 100)
      : activeSession?.progress && activeSession.progress.bytes_expected > 0
        ? Math.min(100, (activeSession.progress.bytes_read / activeSession.progress.bytes_expected) * 100)
        : 0;
  const activeSettings = activeSession?.settings ?? defaultSettings(selectedDevice);
  const activeMessage = activeSession?.message ?? startupMessage;

  useEffect(() => {
    if (channelContextMenu) {
      channelContextMenuSnapshotRef.current = channelContextMenu;
    }
  }, [channelContextMenu]);

  const updateViewport = useCallback(
    (sessionId: string, start: number, samples: number) => {
      updateSession(sessionId, (session) => {
        const sessionTotalSamples = session.summary?.metadata.sample_count ?? 0;
        if (!sessionTotalSamples) {
          return { ...session, viewportStart: 0, viewportSamples: 0 };
        }
        const minimumSamples = minimumViewportSamples(session.summary?.metadata.sample_rate_hz ?? 1);
        // Widen around the centre the view is *already* at, not around the centre
        // the request was computed from.
        //
        // The requested centre is anchor-derived, so it moves with the pointer.
        // Widening around it would hold the span at the floor while the start kept
        // following the anchor — which reads as "zooming turned into panning" every
        // time a key is held at the limit. The view is already at the floor by then,
        // so there is nothing to move.
        const currentCenter = session.viewportStart + session.viewportSamples / 2;
        const requestedSamples = Math.max(samples, minimumSamples);
        const requestedStart =
          samples >= minimumSamples ? start : currentCenter - minimumSamples / 2;
        const viewport = session.busy
          ? normalizeLiveCaptureViewport(
              requestedStart,
              requestedSamples,
              sessionTotalSamples,
              session.summary!.metadata.sample_rate_hz,
              session.viewportMaxSamples ?? undefined,
            )
          : normalizeCaptureViewport(
              requestedStart,
              requestedSamples,
              sessionTotalSamples,
              session.viewportMaxSamples ?? undefined,
            );
        return {
          ...session,
          // The last line of defence for the viewport. Every consumer downstream
          // assumes a finite pair: NaN in `viewportSamples` serialises to `null` in
          // the frame request (the backend rejects the whole frame and the graph
          // goes blank) and paints NaN into every width derived from the viewport,
          // the scrollbar included. Keeping the previous value is the least
          // surprising thing to do with a value that is not a number.
          viewportStart: Number.isFinite(viewport.start) ? viewport.start : session.viewportStart,
          viewportSamples: Number.isFinite(viewport.samples) ? viewport.samples : session.viewportSamples,
          liveViewportMode: session.busy ? "manual" : session.liveViewportMode,
        };
      });
    },
    [updateSession],
  );

  const setGraphViewportInteraction = useCallback(
    (source: "animation" | "waveform", active: boolean) => {
      const sources = graphViewportInteractionSourcesRef.current;
      const wasActive = sources.size > 0;
      if (source === "waveform" && active && viewportAnimationRef.current !== null) {
        window.cancelAnimationFrame(viewportAnimationRef.current);
        viewportAnimationRef.current = null;
        sources.delete("animation");
      }
      if (active) sources.add(source);
      else sources.delete(source);
      const isActive = sources.size > 0;
      graphViewportInteractingRef.current = isActive;
      if (wasActive !== isActive) setGraphViewportInteracting(isActive);
    },
    [],
  );

  const animateViewport = useCallback(
    (sessionId: string, start: number, samples: number, durationMs = 300) => {
      if (viewportAnimationRef.current !== null) {
        window.cancelAnimationFrame(viewportAnimationRef.current);
        // Clear the handle as well: leaving the cancelled id behind made later
        // calls cancel a dead frame, and any early return below used to keep the
        // stale handle alive.
        viewportAnimationRef.current = null;
      }
      const session = sessionsRef.current.find((item) => item.id === sessionId);
      const total = session?.summary?.metadata.sample_count ?? 0;
      if (!session || total <= 0) return;

      const target = session.busy
        ? normalizeLiveCaptureViewport(
            start,
            samples,
            total,
            session.summary!.metadata.sample_rate_hz,
            session.viewportMaxSamples ?? undefined,
          )
        : normalizeCaptureViewport(
            start,
            samples,
            total,
            session.viewportMaxSamples ?? undefined,
          );
      const targetSamples = target.samples;
      const targetStart = target.start;
      const initialStart = session.viewportStart;
      const initialSamples = session.viewportSamples;
      const startedAt = performance.now();
      setGraphViewportInteraction("animation", true);

      const step = (now: number) => {
        const progress = Math.max(0, Math.min(1, (now - startedAt) / durationMs));
        const eased = 1 - Math.pow(1 - progress, 3);
        updateViewport(
          sessionId,
          initialStart + (targetStart - initialStart) * eased,
          initialSamples + (targetSamples - initialSamples) * eased,
        );
        if (progress < 1) {
          viewportAnimationRef.current = window.requestAnimationFrame(step);
        } else {
          viewportAnimationRef.current = null;
          setGraphViewportInteraction("animation", false);
        }
      };

      viewportAnimationRef.current = window.requestAnimationFrame(step);
    },
    [setGraphViewportInteraction, updateViewport],
  );

  /**
   * Apply one discrete viewport step — a keypress — with the same glide a
   * physical wheel notch gets.
   *
   * A single hard step reads as a jump, which is why it is animated at all.
   * Continuous input (a touchpad stream) deliberately is not: it already updates
   * every frame, so interpolating each event would only fight itself. Logic 2
   * splits its zoom the same way and animates a physical wheel but not a touchpad.
   *
   * The backend owns view animations whenever a frame loop is wired, so the
   * intent goes there and the glide is interpolated against the same clock the
   * data is rendered with — the reason `apply_view_intent` exists. Without a loop
   * (the browser preview) the frontend runs the glide itself, with the same
   * duration so the two paths do not feel different.
   */
  const stepViewport = useCallback(
    (
      sessionId: string,
      intent: ViewIntent,
      fallbackStart: number,
      fallbackSamples: number,
    ) => {
      if (hasSessionFrameLoop(sessionId)) {
        dispatchSessionViewIntent(sessionId, intent);
        return;
      }
      animateViewport(sessionId, fallbackStart, fallbackSamples, zoomAnimationDurationMs());
    },
    [animateViewport],
  );

  // Instant viewport moves (fit, scrub, keep-a-sample-visible) must not glide.
  // Route them through the intent path when the frame loop owns the viewport,
  // else write the store, so both paths land immediately instead of the write
  // being discarded under the loop.
  const setViewportNow = useCallback(
    (sessionId: string, start: number, samples: number) => {
      if (hasSessionFrameLoop(sessionId)) {
        dispatchSessionViewIntent(sessionId, { kind: "set", samples, start_sample: start });
        return;
      }
      updateViewport(sessionId, start, samples);
    },
    [updateViewport],
  );

  const zoomViewport = useCallback(
    (factor: number) => {
      if (!activeSession?.summary) return;
      const anchor = activeSession.viewportStart + activeSession.viewportSamples / 2;
      const requestedSamples = activeSession.viewportSamples * factor;
      const nextSamples = activeSession.busy
        ? normalizeLiveCaptureViewport(
            activeSession.viewportStart,
            requestedSamples,
            activeSession.summary.metadata.sample_count,
            activeSession.summary.metadata.sample_rate_hz,
            activeSession.viewportMaxSamples ?? undefined,
          ).samples
        : normalizeCaptureViewport(
            activeSession.viewportStart,
            requestedSamples,
            activeSession.summary.metadata.sample_count,
            activeSession.viewportMaxSamples ?? undefined,
          ).samples;
      if (nextSamples === Math.round(activeSession.viewportSamples)) return;
      // While a capture is backend-driven the frame loop owns the viewport, and
      // the backend's `view` is authoritative. Writing the session store
      // directly is overwritten by the next frame, which is what made the zoom
      // buttons appear to do nothing or to fight the display. Dispatch the
      // intent, exactly as the keyboard path does.
      stepViewport(
        activeSession.id,
        { anchor_ratio: 0.5, duration_ms: zoomAnimationDurationMs(), factor, kind: "zoom" },
        anchor - nextSamples / 2,
        nextSamples,
      );
    },
    [activeSession, stepViewport],
  );

  const fitViewport = useCallback(() => {
    if (!activeSession?.summary) return;
    setViewportNow(activeSession.id, 0, activeSession.summary.metadata.sample_count);
  }, [activeSession, setViewportNow]);

  // The backend-owned frame loop. One per session, created when a capture is
  // loaded and driven by requestAnimationFrame from then on — deliberately
  // outside React, because a pan or zoom frame must not re-render the workbench.
  useEffect(() => {
    if (!useBackendFrameLoop()) return;
    const session = activeSession;
    if (!session?.summary) return;
    const sessionId = session.id;
    const currentSession = () => sessionsRef.current.find((item) => item.id === sessionId);

    ensureSessionFrameLoop(sessionId, {
      analyzers: () => {
        const live = currentSession();
        if (!live) return [];
        return live.analyzers.flatMap((analyzer) => {
          const settings = analyzerDecodeSettings(analyzer, live.analyzers);
          if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
          const tracks = analyzerTrackRequestsForAnalyzer(analyzer);
          if (tracks.length === 0) return [];
          return [
            {
              analyzer_id: analyzer.id,
              backend: analyzer.decoderBackend,
              settings,
              tracks,
            },
          ];
        });
      },
      channels: () => {
        const live = currentSession();
        return live ? visibleDigitalChannelIndexes(live) : [];
      },
      onError: (error) => {
        updateSession(sessionId, (current) => ({ ...current, message: String(error) }));
      },
      request: (intent, frameId, state, options) => {
        const live = currentSession();
        const channels = live ? visibleDigitalChannelIndexes(live) : [];
        // `pixels` is a CSS-pixel budget, matching what the tile pipeline used to
        // send: the canvas multiplies it by the device pixel ratio when it picks
        // a raster width. Sending device pixels here would make it do that twice.
        //
        // Guard the non-finite case: `Math.min(maxPixels, NaN)` is NaN, NaN
        // serialises to `null`, and the backend then rejects the entire frame with
        // `invalid type: null, expected u32`. That blanks the graph and nothing but
        // Fit Capture brings it back, so a bad measurement must not escape here.
        const measuredWidth = live?.canvasWidth;
        const cssWidth =
          typeof measuredWidth === "number" && Number.isFinite(measuredWidth)
            ? Math.max(1, Math.round(measuredWidth))
            : 1_000;
        const maxPixels = channels.length > 16 ? 1_800 : 2_600;
        const pixels = Math.max(1, Math.min(maxPixels, cssWidth));
        // Analyzer tracks ride along on the frame, exactly as they do in Logic.
        // That is what keeps the bubble aggregation in step with a zoom: the
        // backend aggregates for the viewport it is rendering, so the frontend
        // never draws bubbles merged for a scale the user has left behind.
        // A glide frame asks only for the waveform. Decoding on every animation
        // frame multiplied into hundreds of sidecar calls (see `frameLoop.ts`),
        // while the analyzer lanes simply keep their previous contents until the
        // final frame arrives with the decode.
        const analyzers =
          live && !options.suppressAnalyzers
            ? live.analyzers.flatMap((analyzer) => {
              const settings = analyzerDecodeSettings(analyzer, live.analyzers);
              if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
              const tracks = analyzerTrackRequestsForAnalyzer(analyzer);
              if (tracks.length === 0) return [];
              return [
                {
                  analyzer_id: analyzer.id,
                  backend: analyzer.decoderBackend,
                  settings,
                  tracks,
                },
              ];
            })
          : [];
        // The range is a placeholder the backend replaces with the session
        // viewport, but it has to be *valid*: a backend build that predates the
        // intent protocol ignores `view` and renders this range, and an empty one
        // would be rejected outright. The last known viewport is the closest
        // thing to what we are about to ask for.
        //
        // Guarded for the same reason as `pixels` — a non-finite value serialises
        // to `null` and takes the whole frame down with it.
        const viewStart = state.ready && Number.isFinite(state.view.start_sample) ? state.view.start_sample : 0;
        const viewSamples = state.ready && Number.isFinite(state.view.samples) ? state.view.samples : 1;
        const rangeStart = Math.max(0, Math.floor(viewStart));
        const rangeSamples = Math.max(1, Math.ceil(viewStart + viewSamples) - rangeStart);
        return renderGraphFrame(sessionId, {
          frame_id: frameId,
          waveform: {
            start_sample: rangeStart,
            sample_count: rangeSamples,
            pixels,
            channels: channels.length > 0 ? channels : [255],
          },
          analyzer_view: null,
          analyzers,
          view: intent,
        });
      },
      widthPx: () => {
        const live = currentSession();
        const measured = live?.canvasWidth;
        return typeof measured === "number" && Number.isFinite(measured)
          ? Math.max(1, Math.round(measured))
          : 1_000;
      },
    });
    return () => releaseSessionFrameLoop(sessionId);
  }, [
    activeSession?.id,
    activeSession?.summary?.metadata.captured_at,
    updateSession,
  ]);

  // A live capture keeps producing samples, so the loop must keep asking, and
  // the backend has to know it is live: that is what makes it follow a fixed
  // window at the tail instead of fitting the whole capture on every frame.
  const previousSessionBusyRef = useRef(false);
  useEffect(() => {
    if (!useBackendFrameLoop()) return;
    const session = activeSession;
    if (!session?.id || !session.summary) return;
    setSessionFrameLive(session.id, session.busy && !activeRemote);
    void setGraphViewLimits(session.id, {
      live: session.busy,
      maximum_samples: session.viewportMaxSamples ?? null,
      sample_rate_hz: session.summary.metadata.sample_rate_hz,
    }).catch(() => {
      // The loop's own failure handling covers this; the limits are a hint.
    });
    if (previousSessionBusyRef.current && !session.busy) {
      // Leaving follow mode must not snap back to the start of the capture, so
      // pin the viewport the user was already looking at — but pin it against
      // the ceiling a FINISHED capture has.
      //
      // While a capture is running the viewport may legitimately be as wide as
      // the live reserve (500 s at 25 MHz). Pinning that width here re-applied
      // the reserve to a capture that is now a few seconds long, and the trace
      // came back squeezed into a fortieth of the window with the disturbance
      // the user was looking for reduced to a sub-pixel sliver. The frame state
      // still holds the live width at this moment, so it cannot be the ceiling.
      const state = readFrameState(session.id);
      if (state?.ready) {
        const totalSamples = Math.max(1, session.summary.metadata.sample_count);
        const pinned = normalizeCaptureViewport(
          state.view.start_sample,
          state.view.samples,
          totalSamples,
          maximumCaptureViewportSamples(totalSamples),
        );
        dispatchSessionViewIntent(session.id, {
          kind: "set",
          samples: pinned.samples,
          start_sample: pinned.start,
        });
      }
    }
    previousSessionBusyRef.current = session.busy;
  }, [activeSession?.busy, activeSession?.id, activeSession?.summary?.metadata.captured_at,
    activeSession?.summary?.metadata.sample_rate_hz, activeSession?.viewportMaxSamples, activeRemote]);

  useEffect(() => {
    if (!activeRemote || !activeSession?.summary) return;
    invalidateSessionFrame(activeSession.id);
  }, [activeRemote, activeSession?.id, activeSession?.busy, activeSession?.summary?.metadata.sample_count]);

  // Circuit breaker. The backend frame loop replaces the tile pipeline, so if it
  // stops producing usable frames the graph would have no other source. When the
  // loop reports repeated failures the workbench tears it down and the old
  // pipeline takes over again on the next render.
  const [frameLoopHealthy, setFrameLoopHealthy] = useState(false);
  useEffect(() => {
    if (!useBackendFrameLoop()) return;
    const sessionId = activeSession?.id;
    if (!sessionId || !activeSession?.summary) return;
    setFrameLoopHealthy(readFrameHealth(sessionId));
    return subscribeFrameHealth(sessionId, setFrameLoopHealthy);
  }, [activeSession?.id, activeSession?.summary]);

  useEffect(() => {
    if (!useBackendFrameLoop()) return;
    const sessionId = activeSession?.id;
    if (!sessionId || frameLoopHealthy || readFrameHealth(sessionId)) return;
    releaseSessionFrameLoop(sessionId);
  }, [activeSession?.id, frameLoopHealthy]);

  // Channel selection and layout changes do not move the viewport, but they do
  // change what a frame contains, so the loop needs a nudge.
  useEffect(() => {
    if (!useBackendFrameLoop()) return;
    if (!activeSession?.id) return;
    invalidateSessionFrame(activeSession.id);
  }, [activeSession?.id, visibleChannelSignature, graphAnalyzerDecodeSignature]);

  useEffect(() => {
    if (useBackendFrameLoop() && frameLoopHealthy) {
      // The backend frame loop owns the waveform end to end; running this
      // pipeline alongside it would only issue a second set of requests.
      tileRequestSeq.current += 1;
      return;
    }
    if (!activeSession?.summary) {
      tileRequestSeq.current += 1;
      return;
    }

    const sessionSnapshot = activeSession;
    if (
      !sessionSnapshot.busy &&
      graphTileCanServeViewport(
        sessionSnapshot.tile,
        sessionSnapshot.viewportStart,
        sessionSnapshot.viewportSamples,
        sessionSnapshot.summary!.metadata.sample_count,
        sessionSnapshot.canvasWidth,
        visibleChannelIndexes,
      )
    ) {
      return;
    }

    const requestSeq = tileRequestSeq.current + 1;
    tileRequestSeq.current = requestSeq;
    // Live viewport movement is interpolated by WaveformCanvas. A 20 Hz
    // latest-only tile cadence leaves the main thread enough time to paint and
    // mirrors Logic's preference for dropping stale backend frames.
    const minimumRequestIntervalMs = sessionSnapshot.busy ? 50 : 24;
    const requestDelay = Math.max(
      0,
      minimumRequestIntervalMs - (performance.now() - graphRequestLastStartedAtRef.current),
    );
    const requestTimer = window.setTimeout(() => {
      if (graphRequestInFlightRef.current) {
        graphRequestPendingRef.current = true;
        return;
      }
      graphRequestInFlightRef.current = true;
      graphRequestLastStartedAtRef.current = performance.now();
      void (async () => {
      try {
        const overscan = Math.max(64, Math.ceil(sessionSnapshot.viewportSamples * 0.5));
        // Viewport coordinates are fractional so a marker can remain exactly
        // under the zoom anchor. Graph requests target integer samples only.
        const requestStart = Math.max(0, Math.floor(sessionSnapshot.viewportStart - overscan));
        const requestEnd = Math.min(
          sessionSnapshot.summary!.metadata.sample_count,
          Math.ceil(sessionSnapshot.viewportStart + sessionSnapshot.viewportSamples + overscan),
        );
        const requestSamples = Math.max(1, requestEnd - requestStart);
        const pixelScale = requestSamples / Math.max(1, sessionSnapshot.viewportSamples);
        const maxPixels = visibleChannelIndexes.length > 16 ? 1800 : 2600;
        const renderPixels = Math.max(
          1,
          Math.min(maxPixels, Math.round(sessionSnapshot.canvasWidth * pixelScale)),
        );
        const next = await renderGraphFrame(sessionSnapshot.id, {
          frame_id: requestSeq,
          waveform: {
            start_sample: requestStart,
            sample_count: requestSamples,
            pixels: renderPixels,
            channels: visibleChannelIndexes.length > 0 ? visibleChannelIndexes : [255],
          },
          analyzer_view: null,
          analyzers: [],
        });
        const latestSession = sessionsRef.current.find((session) => session.id === sessionSnapshot.id);
        const latestVisibleChannels = latestSession
          ? visibleDigitalChannelIndexes(latestSession)
          : [];
        const canServeLatestViewport =
          latestSession != null &&
          activeSessionIdRef.current === sessionSnapshot.id &&
          next.frame_id === requestSeq &&
          latestVisibleChannels.length > 0 &&
          graphTileCanServeViewport(
            next.tile,
            latestSession.viewportStart,
            latestSession.viewportSamples,
            latestSession.summary!.metadata.sample_count,
            latestSession.canvasWidth,
            latestVisibleChannels,
          );
        if (canServeLatestViewport) {
          updateSession(sessionSnapshot.id, (session) => ({
            ...session,
            tile: {
              ...next.tile,
              channels: next.tile.channels.map((channel) => ({
                ...channel,
                label: session.channelLabels[channel.channel] ?? channel.label,
              })),
            },
          }));
        }
      } catch (error) {
        if (requestSeq === tileRequestSeq.current) {
          updateSession(sessionSnapshot.id, (session) => ({ ...session, message: String(error) }));
        }
      } finally {
        graphRequestInFlightRef.current = false;
        if (graphRequestPendingRef.current) {
          graphRequestPendingRef.current = false;
          setGraphRequestEpoch((epoch) => epoch + 1);
        }
      }
      })();
    }, requestDelay);
    return () => window.clearTimeout(requestTimer);
  }, [
    activeSession?.canvasWidth,
    activeSession?.busy,
    activeSession?.id,
    activeSession?.summary?.metadata.captured_at,
    activeSession?.summary?.metadata.sample_count,
    activeSession?.viewportSamples,
    activeSession?.viewportStart,
    graphRequestEpoch,
    frameLoopHealthy,
    updateSession,
    visibleChannelSignature,
  ]);

  useEffect(() => {
    if (useBackendFrameLoop() && frameLoopHealthy) {
      // Analyzer tracks now ride along on each frame, already aggregated for the
      // viewport that frame rendered. Running this pipeline alongside it would
      // render every analyzer twice per cycle.
      analyzerRenderRequestSeq.current += 1;
      analyzerRenderRequestDirtyRef.current = false;
      return;
    }
    if (!activeSession?.summary) {
      analyzerRenderRequestSeq.current += 1;
      analyzerRenderRequestDirtyRef.current = false;
      return;
    }
    if (!activeSession.analyzers.some(analyzerCanRunDecoder)) {
      analyzerRenderRequestSeq.current += 1;
      analyzerRenderRequestDirtyRef.current = false;
      return;
    }

    analyzerRenderRequestDirtyRef.current = true;
    if (analyzerRenderRequestInFlightRef.current) {
      if (graphViewportInteracting) analyzerRenderRequestSeq.current += 1;
      analyzerRenderRequestPendingRef.current = true;
      return;
    }
    if (analyzerRenderRequestTimerRef.current !== null) return;

    const minimumRequestIntervalMs = analyzerRenderRequestIntervalMs(
      graphViewportInteracting,
      activeSession.busy,
    );
    const requestDelay = Math.max(
      0,
      minimumRequestIntervalMs -
        (performance.now() - analyzerRenderRequestLastStartedAtRef.current),
    );
    analyzerRenderRequestTimerRef.current = window.setTimeout(() => {
      analyzerRenderRequestTimerRef.current = null;
      if (analyzerRenderRequestInFlightRef.current) {
        analyzerRenderRequestPendingRef.current = true;
        return;
      }

      const sessionSnapshot = sessionsRef.current.find(
        (session) => session.id === activeSessionIdRef.current,
      );
      if (!sessionSnapshot?.summary) return;
      const overscan = Math.max(64, Math.ceil(sessionSnapshot.viewportSamples * 0.5));
      const requestStart = Math.max(0, Math.floor(sessionSnapshot.viewportStart - overscan));
      const requestEnd = Math.min(
        sessionSnapshot.summary.metadata.sample_count,
        Math.ceil(sessionSnapshot.viewportStart + sessionSnapshot.viewportSamples + overscan),
      );
      const requestSamples = Math.max(1, requestEnd - requestStart);
      const pixelScale = requestSamples / Math.max(1, sessionSnapshot.viewportSamples);
      const renderPixels = Math.max(
        1,
        Math.min(2_600, Math.round(sessionSnapshot.canvasWidth * pixelScale)),
      );
      const requestedAnalyzerViewport = {
        pixels: renderPixels,
        sampleCount: requestSamples,
        startSample: requestStart,
      };
      const analyzerRequestItems = sessionSnapshot.analyzers.flatMap((analyzer) => {
        const settings = analyzerDecodeSettings(analyzer, sessionSnapshot.analyzers);
        if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
        const tracks = analyzerTrackRequestsForAnalyzer(analyzer);
        if (tracks.length === 0) return [];
        const signature = getAnalyzerDecodeSignature(analyzer, sessionSnapshot.analyzers);
        return [
          {
            analyzer,
            request: {
              analyzer_id: analyzer.id,
              backend: analyzer.decoderBackend,
              settings,
              tracks,
            },
            signature,
          },
        ];
      });
      const analyzerRequests = analyzerRequestItems.map((item) => item.request);
      if (analyzerRequests.length === 0) return;
      const analyzerRequestItemsById = new Map(
        analyzerRequestItems.map((item) => [item.analyzer.id, item]),
      );
      const requestDecodeSignatures = new Map(
        analyzerRequestItems.map((item) => [item.analyzer.id, item.signature]),
      );
      const localAnalyzerIds = new Set<string>();
      const localAnalyzerResults: Array<{ analyzer_id: string; tracks: AnalyzerTrackWindow[] }> = [];
      const backendAnalyzerRequests = [];
      const localRenderStartedAt = performance.now();
      let localTrackCount = 0;
      let servedAnalyzerCount = 0;
      for (const { analyzer, request, signature } of analyzerRequestItems) {
        if (
          analyzer.renderedDecodeSignature === signature &&
          analyzer.renderedViewport &&
          analyzerRenderedTracksMatchRequests(analyzer.renderedTracks, request.tracks) &&
          analyzerRenderViewportCanServe(
            analyzer.renderedViewport,
            requestedAnalyzerViewport,
            sessionSnapshot.busy,
            {
              sampleCount: sessionSnapshot.summary.metadata.sample_count,
              startSample: 0,
            },
          )
        ) {
          servedAnalyzerCount += 1;
          continue;
        }
        if (
          analyzerCanRenderTracksLocally(analyzer, signature, sessionSnapshot.busy) &&
          !hasWorkbenchRuntime()
        ) {
          localTrackCount += request.tracks.length;
          localAnalyzerIds.add(analyzer.id);
          localAnalyzerResults.push({
            analyzer_id: analyzer.id,
            tracks: request.tracks.map((track) =>
              buildLocalAnalyzerTrackWindow(
                analyzer.decodedFrames,
                track,
                requestStart,
                requestSamples,
                renderPixels,
              ),
            ),
          });
        } else {
          backendAnalyzerRequests.push(request);
        }
      }
      if (localTrackCount > 0) {
        traceAnalyzerPerformance(
          "local_track_window",
          localRenderStartedAt,
          `analyzers=${localAnalyzerResults.length} tracks=${localTrackCount}`,
        );
      }
      if (localAnalyzerResults.length === 0 && backendAnalyzerRequests.length === 0) {
        analyzerRenderRequestDirtyRef.current = servedAnalyzerCount !== analyzerRequests.length;
        return;
      }

      analyzerRenderRequestDirtyRef.current = false;
      analyzerRenderRequestInFlightRef.current = true;
      analyzerRenderRequestLastStartedAtRef.current = performance.now();
      const requestSeq = analyzerRenderRequestSeq.current + 1;
      analyzerRenderRequestSeq.current = requestSeq;
      const pendingRenderAnalyzerIds = new Set(
        backendAnalyzerRequests
          .map((request) => analyzerRequestItemsById.get(request.analyzer_id))
          .filter((item): item is (typeof analyzerRequestItems)[number] =>
            Boolean(
              item &&
                item.analyzer.renderedDecodeSignature !== item.signature,
            ),
          )
          .map((item) => item.analyzer.id),
      );
      if (pendingRenderAnalyzerIds.size > 0) {
        updateSession(sessionSnapshot.id, (session) => ({
          ...session,
          analyzers: session.analyzers.map((analyzer) =>
            pendingRenderAnalyzerIds.has(analyzer.id)
              ? {
                  ...analyzer,
                  renderBusy: true,
                  renderProgress: Math.max(5, Math.min(94, analyzer.renderProgress)),
                }
              : analyzer,
          ),
        }));
      }
      const renderStartedAt = performance.now();
      const renderProgressTimer =
        pendingRenderAnalyzerIds.size > 0
          ? window.setInterval(() => {
              const elapsed = performance.now() - renderStartedAt;
              // The native analyzer is a batch API. Keep the UI moving while
              // it is working, then only show the checkmark after the result
              // has been committed.
              updateSession(sessionSnapshot.id, (session) => {
                // Bail out when nothing actually moves.
                //
                // This used to replace the analyzers array unconditionally every
                // 100 ms. The progress curve flattens quickly, so most ticks
                // changed no value, yet each one still produced a new session
                // object and re-ran every derived computation in the workbench
                // (frame table, bubble layout, viewport memos). That is what kept
                // the CPU pinned while the decoder panel was open.
                let changed = false;
                const analyzers = session.analyzers.map((analyzer) => {
                  if (!pendingRenderAnalyzerIds.has(analyzer.id) || !analyzer.renderBusy) {
                    return analyzer;
                  }
                  const nextProgress = nextAnalyzerRenderProgress(
                    analyzer.renderProgress,
                    elapsed,
                  );
                  if (nextProgress === null) return analyzer;
                  changed = true;
                  return { ...analyzer, renderProgress: nextProgress };
                });
                return changed ? { ...session, analyzers } : session;
              });
            }, 100)
          : null;
      void (async () => {
        try {
          let backendAnalyzerResults: Array<{ analyzer_id: string; tracks: AnalyzerTrackWindow[] }> = [];
          if (backendAnalyzerRequests.length > 0) {
            const next = await renderGraphFrame(sessionSnapshot.id, {
              frame_id: requestSeq,
              waveform: {
                start_sample: requestStart,
                sample_count: requestSamples,
                pixels: renderPixels,
                channels: [255],
              },
              include_tile: false,
              analyzer_view: {
                start_sample: requestStart,
                sample_count: requestSamples,
                pixels: renderPixels,
                channels: [],
              },
              analyzers: backendAnalyzerRequests,
            });
            if (next.frame_id !== requestSeq) return;
            backendAnalyzerResults = next.analyzers;
          }
          if (
            requestSeq === analyzerRenderRequestSeq.current &&
            activeSessionIdRef.current === sessionSnapshot.id
          ) {
            const commitStarted = performance.now();
            const analyzerResults = new Map(
              [...localAnalyzerResults, ...backendAnalyzerResults].map((result) => [
                result.analyzer_id,
                result,
              ]),
            );
            const requestedTrackCounts = new Map(
              analyzerRequests.map((request) => [request.analyzer_id, request.tracks.length]),
            );
            updateSession(sessionSnapshot.id, (session) => {
              const nextAnalyzers = session.analyzers.map((analyzer) => {
                const result = analyzerResults.get(analyzer.id);
                if (!result) return analyzer;
                const requestedTrackCount = requestedTrackCounts.get(analyzer.id) ?? 0;
                const incomingTracks =
                  result.tracks.length === 0 && requestedTrackCount > 0
                    ? analyzer.renderedTracks
                    : result.tracks;
                const preservedTracks = session.busy
                  ? preserveLiveAnalyzerTracks(analyzer.renderedTracks, incomingTracks)
                  : incomingTracks;
                const renderedTracks = reuseAnalyzerTrackWindows(analyzer.renderedTracks, preservedTracks);
                const decodedFrames = localAnalyzerIds.has(analyzer.id)
                  ? analyzer.decodedFrames
                  : mergeAnalyzerTrackFrames(
                      analyzer.decodedFrames,
                      incomingTracks,
                      ANALYZER_RENDERED_FRAME_CACHE_LIMIT,
                    );
                const renderedDecodeSignature =
                  requestDecodeSignatures.get(analyzer.id) ?? analyzer.renderedDecodeSignature;
                const renderedViewport =
                  analyzerResults.has(analyzer.id)
                    ? requestedAnalyzerViewport
                    : analyzer.renderedViewport;
                const renderBusy = pendingRenderAnalyzerIds.has(analyzer.id)
                  ? false
                  : analyzer.renderBusy;
                const renderProgress = pendingRenderAnalyzerIds.has(analyzer.id)
                  ? 100
                  : analyzer.renderProgress;
                if (
                  decodedFrames === analyzer.decodedFrames &&
                  renderedTracks === analyzer.renderedTracks &&
                  renderedDecodeSignature === analyzer.renderedDecodeSignature &&
                  renderedViewport === analyzer.renderedViewport &&
                  renderBusy === analyzer.renderBusy &&
                  renderProgress === analyzer.renderProgress
                ) {
                  return analyzer;
                }
                return {
                  ...analyzer,
                  decodedFrames,
                  renderedTracks,
                  renderedDecodeSignature,
                  renderedViewport,
                  renderBusy,
                  renderProgress,
                };
              });
              const changedAnalyzerCount = nextAnalyzers.reduce(
                (count, analyzer, index) => count + (analyzer === session.analyzers[index] ? 0 : 1),
                0,
              );
              traceAnalyzerPerformance(
                "state_commit",
                commitStarted,
                `analyzers=${nextAnalyzers.length} changed=${changedAnalyzerCount}`,
              );
              if (changedAnalyzerCount === 0) return session;
              return { ...session, analyzers: nextAnalyzers };
            });
          }
        } catch (error) {
          if (requestSeq === analyzerRenderRequestSeq.current) {
            updateSession(sessionSnapshot.id, (session) => ({
              ...session,
              analyzers: session.analyzers.map((analyzer) =>
                pendingRenderAnalyzerIds.has(analyzer.id)
                  ? { ...analyzer, renderBusy: false, renderProgress: 0 }
                  : analyzer,
              ),
              message: String(error),
            }));
          }
        } finally {
          if (renderProgressTimer !== null) window.clearInterval(renderProgressTimer);
          analyzerRenderRequestInFlightRef.current = false;
          if (
            analyzerRenderRequestPendingRef.current ||
            analyzerRenderRequestDirtyRef.current
          ) {
            analyzerRenderRequestPendingRef.current = false;
            setAnalyzerRenderRequestEpoch((epoch) => epoch + 1);
          }
        }
      })();
    }, requestDelay);
  }, [
    activeSession?.busy,
    activeSession?.canvasWidth,
    activeSession?.id,
    activeSession?.summary?.metadata.captured_at,
    activeSession?.summary?.metadata.sample_count,
    activeSession?.viewportSamples,
    activeSession?.viewportStart,
    analyzerRenderRequestEpoch,
    frameLoopHealthy,
    graphAnalyzerDecodeSignature,
    graphViewportInteracting,
    updateSession,
  ]);

  useEffect(() => {
    return () => {
      if (analyzerRenderRequestTimerRef.current !== null) {
        window.clearTimeout(analyzerRenderRequestTimerRef.current);
      }
      analyzerRenderRequestSeq.current += 1;
    };
  }, []);

  const rangeMeasurementSignature =
    activeSession?.rangeMeasurements
      .map((range) => `${range.id}:${range.channelIndex}:${range.startSample}:${range.endSample}`)
      .join("|") ?? "";

  useEffect(() => {
    if (!activeSession?.summary || activeSession.rangeMeasurements.length === 0) return;
    const sessionSnapshot = activeSession;
    const timeout = window.setTimeout(() => {
      sessionSnapshot.rangeMeasurements.forEach((range) => {
        const statsKey = [
          sessionSnapshot.summary!.metadata.captured_at,
          sessionSnapshot.summary!.metadata.sample_count,
          range.channelIndex,
          range.startSample,
          range.endSample,
        ].join(":");
        if (range.measurementStatsKey === statsKey && range.measurementStats && !range.measurementError) {
          return;
        }

        const requestKey = `${sessionSnapshot.id}:${range.id}`;
        const requestSeq = (rangeMeasurementRequestSeq.current[requestKey] ?? 0) + 1;
        rangeMeasurementRequestSeq.current[requestKey] = requestSeq;
        updateSession(sessionSnapshot.id, (current) => ({
          ...current,
          rangeMeasurements: current.rangeMeasurements.map((item) =>
            item.id === range.id
              ? {
                  ...item,
                  measurementError: null,
                  measurementStatsBusy: true,
                  measurements: ensureRangeMeasurementIds(item.measurements),
                }
              : item,
          ),
        }));

        void measureDigitalRange(sessionSnapshot.id, {
          channel: range.channelIndex,
          start_sample: range.startSample,
          end_sample: range.endSample,
        })
          .then((stats) => {
            if (requestSeq !== rangeMeasurementRequestSeq.current[requestKey]) return;
            updateSession(sessionSnapshot.id, (current) => ({
              ...current,
              rangeMeasurements: current.rangeMeasurements.map((item) =>
                item.id === range.id
                  ? {
                      ...item,
                      measurementError: null,
                      measurementStats: stats,
                      measurementStatsBusy: false,
                      measurementStatsKey: statsKey,
                      measurements: ensureRangeMeasurementIds(item.measurements),
                    }
                  : item,
              ),
            }));
          })
          .catch((error) => {
            if (requestSeq !== rangeMeasurementRequestSeq.current[requestKey]) return;
            updateSession(sessionSnapshot.id, (current) => ({
              ...current,
              rangeMeasurements: current.rangeMeasurements.map((item) =>
                item.id === range.id
                  ? {
                      ...item,
                      measurementError: String(error),
                      measurementStatsBusy: false,
                      measurementStatsKey: statsKey,
                    }
                  : item,
              ),
            }));
          });
      });
    }, 45);
    return () => window.clearTimeout(timeout);
  }, [
    activeSession?.id,
    activeSession?.summary?.metadata.captured_at,
    activeSession?.summary?.metadata.sample_count,
    rangeMeasurementSignature,
    updateSession,
  ]);

  async function runCaptureForSession(session: UiSession, deviceId: string) {
    const sessionRemote = remoteRuntimeForSession(session.id);
    const sessionRemoteOnline = remote
      ? remoteOnline
      : (desktopRemotesRef.current.find((h) => h.runtime === sessionRemote)?.online ?? true);
    if (sessionRemote && (!sessionRemote.connection.can_capture || !sessionRemoteOnline)) {
      updateSession(session.id, (current) => ({ ...current, message: i18n.t("remote:permissionMissing") }));
      return;
    }
    if (captureSessionRef.current || sessionsRef.current.some((current) => current.busy)) {
      updateSession(session.id, (current) => ({
        ...current,
        message: i18n.t("advanced:mcpCaptureBusy"),
      }));
      return;
    }
    if (session.readOnly) {
      updateSession(session.id, (current) => ({
        ...current,
        message: statusT("captureReadOnly"),
      }));
      return;
    }
    if (!capabilitiesForDevice(deviceId)) {
      updateSession(session.id, (current) => ({
        ...current,
        message: deviceCapabilityErrorsById[deviceId]
          ? `Cannot access device: ${deviceCapabilityErrorsById[deviceId]}`
          : "Device capabilities are unavailable. Refresh the device before capturing.",
      }));
      return;
    }
    const captureDevice = allDevices.find((device) => device.id === deviceId) ?? selected;
    const nextSettings = clampCaptureSettingsToCapabilities(
      settingsFromDeviceSettings(session, deviceId),
      capabilitiesForDevice(deviceId),
    );
    if (nextSettings.enabled_channels.length === 0) {
      updateSession(session.id, (current) => ({
        ...current,
        message: statusT("enableChannelFirst"),
      }));
      return;
    }
    let protocolTrigger: ProtocolTriggerConfig | undefined;
    try {
      protocolTrigger = buildProtocolTrigger(session.analyzerTrigger, session.analyzers, nextSettings, hasWorkbenchRuntime());
    } catch (error) {
      const message = error instanceof ProtocolTriggerValidationError
        ? i18n.t(`analyzers:protocolTriggerError.${error.code}`) : String(error);
      updateSession(session.id, (current) => ({ ...current, message }));
      return;
    }
    captureSessionRef.current = session.id;
    setDraftSelectedDevice(deviceId);
    updateSession(session.id, (current) => ({
      ...current,
      selectedDevice: deviceId,
      settings: nextSettings,
      busy: true,
      // Carry the user's zoom into the next capture in this session.
      //
      // Saleae's free-run/timer preset does the same thing ("ZoomOnly"): the time
      // scale survives a re-capture and only the pan is reset. Two details matter
      // here. `liveViewportMode` has to come along too, because otherwise
      // applyLiveCaptureSummary recomputes the default window from
      // `defaultCaptureViewportSamples` and silently discards the zoom we just
      // kept. And the zoom is only carried when the session already holds a
      // capture — on a first capture there is no user intent to preserve.
      liveViewportMode: current.summary ? "manual" : "auto",
      viewportStart: 0,
      viewportSamples: current.summary ? current.viewportSamples : 1,
      viewportMaxSamples: null,
      progress: null,
      memoryUsage: {
        buffer_bytes: nextSettings.buffer_size_mb * 1024 * 1024,
        sample_bytes: 0,
        index_bytes: 0,
        analyzer_bytes: 0,
        total_bytes: 0,
      },
      rangePlacement: null,
      rangeMeasurements: [],
      timingMarkerPlacement: null,
      timingMarkers: [],
      waveformAnnotations: [],
      workbenchSnapshot: null,
      analyzers: current.analyzers.map((analyzer) => ({
        ...analyzer,
        protocolBubbles: [],
        decodedFrameCount: 0,
        decodedFrames: [],
        decodedFramesComplete: false,
        decodedDecodeSignature: null,
        previousFrame: null,
        nextFrame: null,
        renderedTracks: [],
        renderedViewport: null,
        renderedDecodeSignature: null,
        renderBusy: false,
        renderProgress: 0,
        decodeBusy: false,
        decodeProgress: 0,
        highlightedFrameIndex: null,
      })),
      diagnostics: [],
      message: protocolTrigger ? i18n.t("analyzers:protocolTriggerWaiting") :
        nextSettings.trigger_enabled && captureDevice?.kind === "Usb"
          ? statusT("preparingTrigger", {
            channel: nextSettings.trigger_channel,
            kind: nextSettings.trigger_kind.toLowerCase(),
          })
          : captureDevice?.kind === "Usb"
            ? statusT("preparingDeviceAndCapturing")
            : statusT("capturing"),
    }));
    try {
      const demoAnalyzers = session.analyzers
        .filter(analyzerCanRunDecoder)
        .flatMap((analyzer) => {
          const settings = analyzerDecodeSettings(analyzer, session.analyzers);
          return settings === null ? [] : [{ backend: analyzer.decoderBackend, settings }];
        });
      const next = await startCapture(
        session.id,
        nextSettings,
        {
          onProgress: (progress) => {
            queueCaptureUiUpdate(session.id, { progress });
          },
          onSummary: (summary) => {
            queueCaptureUiUpdate(session.id, { summary });
          },
          onTrigger: (trigger) => {
            updateSession(session.id, (current) => current.busy ? applyCaptureTrigger(current, trigger) : current);
          },
        },
        demoAnalyzers,
        protocolTrigger,
      );
      pendingCaptureUiRef.current.delete(session.id);
      updateSession(session.id, (current) => {
        const completedViewport = completedCaptureViewport(
          current,
          next,
          preferencesRef.current.panToTrigger,
        );
        return {
          ...(next.metadata.trigger
            ? applyCaptureTrigger(applyLiveCaptureSummary(current, next), next.metadata.trigger)
            : applyLiveCaptureSummary(current, next)),
          ...completedViewport,
          cursorState: {
            ...defaultCursorState(next.metadata.sample_count, next.metadata.channel_count),
            visible: current.cursorState.visible,
          },
          analyzers: current.analyzers.map((analyzer) => ({
            ...analyzer,
            protocolBubbles: [],
            decodedFrameCount: 0,
            decodedFrames: [],
            decodedFramesComplete: false,
            decodedDecodeSignature: null,
            previousFrame: null,
            nextFrame: null,
            renderedTracks: [],
            renderedViewport: null,
            renderedDecodeSignature: null,
            renderBusy: false,
            renderProgress: 0,
            decodeBusy: false,
            decodeProgress: 0,
            highlightedFrameIndex: null,
          })),
          message: captureCompletionMessage(next),
        };
      });
    } catch (error) {
      pendingCaptureUiRef.current.delete(session.id);
      const stoppedEmpty = error === "capture_stopped_empty" || error instanceof RemoteCaptureCancelled;
      const message = stoppedEmpty ? statusT("captureStoppedEmpty") : String(error);
      updateSession(session.id, (current) => stoppedEmpty || (sessionRemote && !sessionRemote.owns(session.id))
        ? clearCapture(current, message) : { ...current, message });
    } finally {
      updateSession(session.id, (current) => ({ ...current, busy: false }));
      if (captureSessionRef.current === session.id) {
        captureSessionRef.current = null;
      }
    }
  }

  async function handleCapture() {
    const session = activeSession ?? createSession(selectedDevice);
    await runCaptureForSession(session, session.selectedDevice);
  }

  async function handleStartWithDevice(deviceId: string) {
    const session = activeSession ?? createSession(deviceId);
    await runCaptureForSession({ ...session, selectedDevice: deviceId, settings: { ...session.settings, device_id: deviceId } }, deviceId);
  }

  async function handleDecodeAnalyzer(sessionId: string, analyzerId: string, silent = false) {
    const session = sessionsRef.current.find((item) => item.id === sessionId);
    const analyzer = session?.analyzers.find((item) => item.id === analyzerId);
    if (!session?.summary || !analyzer || !analyzerCanRunDecoder(analyzer)) return;
    const settings = analyzerDecodeSettings(analyzer, session.analyzers);
    if (!settings) return;
    const decodeSignature = getAnalyzerDecodeSignature(analyzer, session.analyzers);
    const requestKey = `${sessionId}:${analyzerId}`;
    const requestSeq = (analyzerRequestSeq.current[requestKey] ?? 0) + 1;
    analyzerRequestSeq.current[requestKey] = requestSeq;
    const decodeStartedAt = performance.now();
    const decodeProgressTimer = window.setInterval(() => {
      const elapsed = performance.now() - decodeStartedAt;
      const progress = Math.min(94, 6 + 88 * (1 - Math.exp(-elapsed / 2_000)));
      const current = sessionsRef.current.find((item) => item.id === sessionId);
      if (!current?.analyzers.some((item) => item.id === analyzerId && item.decodeBusy)) return;
      updateSession(session.id, (currentSession) => ({
        ...currentSession,
        analyzers: currentSession.analyzers.map((item) =>
          item.id === analyzerId && item.decodeBusy
            ? { ...item, decodeProgress: Math.max(item.decodeProgress, progress) }
            : item,
        ),
      }));
    }, 100);
    updateSession(session.id, (current) => ({
      ...current,
      analyzers: current.analyzers.map((item) =>
        item.id === analyzerId
          ? { ...item, decodeFailureKey: undefined, decodeBusy: true, decodeProgress: Math.max(5, item.decodeProgress) }
          : item,
      ),
    }));
    try {
      const useLazySummary = !analyzer.hla && analyzerUsesLazyNativeSummary(analyzer.decoderBackend);
      const frames = useLazySummary
        ? []
        : normalizeDecodedFrameOrder(
            await decodeAnalyzerFrames(session.id, settings, analyzer.decoderBackend),
          );
      const frameCount = useLazySummary ? lazyNativeAnalyzerFrameCount(analyzer) : frames.length;
      if (requestSeq !== analyzerRequestSeq.current[requestKey]) return;
      updateSession(session.id, (current) => ({
        ...current,
        analyzers: current.analyzers.map((item) =>
          item.id === analyzerId && getAnalyzerDecodeSignature(item, current.analyzers) === decodeSignature
            ? {
                ...item,
                protocolBubbles: [],
                decodedFrameCount: frameCount,
                decodedFrames: frames,
                decodedFramesComplete: !useLazySummary,
                decodedDecodeSignature: decodeSignature,
                previousFrame: null,
                nextFrame: null,
                decodeBusy: false,
                decodeProgress: useLazySummary ? 0 : 100,
                highlightedFrameIndex: null,
              }
            : item,
        ),
        message: silent
          ? current.message
          : useLazySummary
            ? `${analyzer.name} ready; visible data will decode as you browse`
            : `Decoded ${frameCount} frame${frameCount === 1 ? "" : "s"} with ${analyzer.name}`,
      }));
      setAnalyzerRenderRequestEpoch((epoch) => epoch + 1);
    } catch (error) {
      if (requestSeq !== analyzerRequestSeq.current[requestKey]) return;
      updateSession(session.id, (current) => ({
        ...current,
        analyzers: current.analyzers.map((item) =>
          item.id === analyzerId ? { ...item, decodeBusy: false, decodeProgress: 0 } : item,
        ),
        message: String(error),
      }));
    } finally {
      window.clearInterval(decodeProgressTimer);
    }
  }

  async function handleDecodeAnalyzerBatch(sessionId: string, analyzerIds: string[], silent = true) {
    const session = sessionsRef.current.find((item) => item.id === sessionId);
    if (!session?.summary || analyzerIds.length === 0) return;
    const requestedIds = new Set(analyzerIds);
    const requests = session.analyzers.flatMap((analyzer) => {
      if (!requestedIds.has(analyzer.id) || !analyzerCanRunDecoder(analyzer)) return [];
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      const signature = getAnalyzerDecodeSignature(analyzer, session.analyzers);
      if (!settings || analyzer.decodedDecodeSignature === signature) return [];
      return [{
        analyzer,
        backend: analyzer.decoderBackend,
        requestSeq: (analyzerRequestSeq.current[`${sessionId}:${analyzer.id}`] ?? 0) + 1,
        settings,
        signature,
      }];
    });
    if (requests.length === 0) return;
    requests.forEach((request) => {
      analyzerRequestSeq.current[`${sessionId}:${request.analyzer.id}`] = request.requestSeq;
    });
    const requestIds = new Set(requests.map((request) => request.analyzer.id));
    const decodeStartedAt = performance.now();
    const decodeProgressTimer = window.setInterval(() => {
      const elapsed = performance.now() - decodeStartedAt;
      const progress = Math.min(94, 6 + 88 * (1 - Math.exp(-elapsed / 2_000)));
      const current = sessionsRef.current.find((item) => item.id === sessionId);
      if (!current?.analyzers.some((item) => requestIds.has(item.id) && item.decodeBusy)) return;
      updateSession(sessionId, (currentSession) => ({
        ...currentSession,
        analyzers: currentSession.analyzers.map((item) =>
          requestIds.has(item.id) && item.decodeBusy
            ? { ...item, decodeProgress: Math.max(item.decodeProgress, progress) }
            : item,
        ),
      }));
    }, 100);
    updateSession(sessionId, (current) => ({
      ...current,
      analyzers: current.analyzers.map((item) =>
        requestIds.has(item.id)
          ? { ...item, decodeBusy: true, decodeProgress: Math.max(5, item.decodeProgress) }
          : item,
      ),
    }));

    try {
      const lazySummaryRequests = requests.filter((request) =>
        !request.analyzer.hla && analyzerUsesLazyNativeSummary(request.backend),
      );
      const fullRequests = requests.filter((request) => !lazySummaryRequests.includes(request));
      const decoded = fullRequests.length > 0
        ? await decodeAnalyzerFrameBatch(
            sessionId,
            fullRequests.map((request) => ({
              analyzer_id: request.analyzer.id,
              backend: request.backend,
              settings: request.settings,
            })),
          )
        : [];
      const decodedByAnalyzer = new Map(
        decoded.map((result) => [
          result.analyzer_id,
          normalizeDecodedFrameOrder(result.frames),
        ]),
      );
      const summarizedByAnalyzer = new Map(
        lazySummaryRequests.map((request) => [
          request.analyzer.id,
          lazyNativeAnalyzerFrameCount(request.analyzer),
        ]),
      );
      const signaturesByAnalyzer = new Map(
        requests.map((request) => [request.analyzer.id, request.signature]),
      );
      const validIds = new Set(
        requests
          .filter((request) =>
            analyzerRequestSeq.current[`${sessionId}:${request.analyzer.id}`] === request.requestSeq,
          )
          .map((request) => request.analyzer.id),
      );
      if (validIds.size === 0) return;
      updateSession(sessionId, (current) => ({
        ...current,
        analyzers: current.analyzers.map((item) => {
          if (!validIds.has(item.id)) return item;
          if (getAnalyzerDecodeSignature(item, current.analyzers) !== signaturesByAnalyzer.get(item.id)) return item;
          const frames = decodedByAnalyzer.get(item.id);
          const summarizedFrameCount = summarizedByAnalyzer.get(item.id);
          if (!frames && summarizedFrameCount === undefined) {
            return { ...item, decodeBusy: false, decodeProgress: 0 };
          }
          if (summarizedFrameCount !== undefined) {
            return {
              ...item,
              protocolBubbles: [],
              decodedFrameCount: summarizedFrameCount,
              decodedFrames: [],
              decodedFramesComplete: false,
              decodedDecodeSignature: signaturesByAnalyzer.get(item.id) ?? getAnalyzerDecodeSignature(item, current.analyzers),
              previousFrame: null,
              nextFrame: null,
              decodeBusy: false,
              decodeProgress: 0,
              highlightedFrameIndex: null,
            };
          }
          const completeFrames = frames ?? [];
          return {
            ...item,
            protocolBubbles: [],
            decodedFrameCount: completeFrames.length,
            decodedFrames: completeFrames,
            decodedFramesComplete: true,
            decodedDecodeSignature: signaturesByAnalyzer.get(item.id) ?? getAnalyzerDecodeSignature(item, current.analyzers),
            previousFrame: null,
            nextFrame: null,
            decodeBusy: false,
            decodeProgress: 100,
            highlightedFrameIndex: null,
          };
        }),
        message: silent
          ? current.message
          : `Decoded ${validIds.size} analyzer${validIds.size === 1 ? "" : "s"}`,
      }));
      setAnalyzerRenderRequestEpoch((epoch) => epoch + 1);
    } catch (error) {
      updateSession(sessionId, (current) => ({
        ...current,
        analyzers: current.analyzers.map((item) =>
          requestIds.has(item.id) ? { ...item, decodeBusy: false, decodeProgress: 0 } : item,
        ),
        message: String(error),
      }));
    } finally {
      window.clearInterval(decodeProgressTimer);
    }
  }

  async function handleWarmSaleaeNativeAnalyzers(sessionId: string, analyzerIds: string[]) {
    const session = sessionsRef.current.find((item) => item.id === sessionId);
    if (!session?.summary || session.busy || analyzerIds.length === 0) return;
    const captureIdentity = `${session.summary.metadata.captured_at}:${session.summary.metadata.sample_count}`;
    const requestedIds = new Set(analyzerIds);
    const requests = session.analyzers.flatMap((analyzer) => {
      const signature = getAnalyzerDecodeSignature(analyzer, session.analyzers);
      if (
        !requestedIds.has(analyzer.id) ||
        analyzer.decodeFailureKey === JSON.stringify([captureIdentity, signature]) ||
        analyzer.decoderBackend !== "saleae_native" ||
        analyzer.decodedFramesComplete ||
        analyzer.decodeBusy ||
        analyzer.decodeProgress >= 100 ||
        analyzer.decodedDecodeSignature !== signature ||
        analyzer.decodedFrameCount <= 0 ||
        !analyzerCanRunDecoder(analyzer)
      ) {
        return [];
      }
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      if (!settings) return [];
      return [{
        analyzer,
        requestSeq: (analyzerRequestSeq.current[`${sessionId}:${analyzer.id}`] ?? 0) + 1,
        settings,
        signature,
      }];
    });
    if (requests.length === 0) return;

    requests.forEach((request) => {
      analyzerRequestSeq.current[`${sessionId}:${request.analyzer.id}`] = request.requestSeq;
    });
    const requestIds = new Set(requests.map((request) => request.analyzer.id));
    const signaturesByAnalyzer = new Map(
      requests.map((request) => [request.analyzer.id, request.signature]),
    );
    const decodeStartedAt = performance.now();
    updateSession(sessionId, (current) => ({
      ...current,
      analyzers: current.analyzers.map((item) =>
        requestIds.has(item.id)
          ? { ...item, decodeBusy: true, decodeProgress: Math.max(1, item.decodeProgress) }
          : item,
      ),
    }));

    try {
      while (true) {
        const progressResults = await decodeSaleaeAnalyzerBackgroundStep(
          sessionId,
          requests.map((request) => ({
            analyzer_id: request.analyzer.id,
            backend: request.analyzer.decoderBackend,
            settings: request.settings,
          })),
        );
        const validIds = new Set(
          requests
            .filter((request) =>
              analyzerRequestSeq.current[`${sessionId}:${request.analyzer.id}`] === request.requestSeq,
            )
            .map((request) => request.analyzer.id),
        );
        const currentSession = sessionsRef.current.find((item) => item.id === sessionId);
        const currentCaptureIdentity = currentSession?.summary
          ? `${currentSession.summary.metadata.captured_at}:${currentSession.summary.metadata.sample_count}`
          : null;
        if (validIds.size === 0 || currentCaptureIdentity !== captureIdentity) return;
        const progressByAnalyzer = new Map(
          progressResults.map((progress) => [progress.analyzer_id, progress]),
        );
        const cancelled = progressResults.some((progress) => progress.cancelled);
        const paused = !cancelled && graphViewportInteractingRef.current;
        updateSession(sessionId, (current) => ({
          ...current,
          analyzers: current.analyzers.map((item) => {
            if (!validIds.has(item.id)) return item;
            const progress = progressByAnalyzer.get(item.id);
            const signature = signaturesByAnalyzer.get(item.id);
            if (!progress || !signature || getAnalyzerDecodeSignature(item, current.analyzers) !== signature) {
              return { ...item, decodeBusy: false, decodeProgress: 0 };
            }
            const progressPercent = progress.complete
              ? 100
              : Math.max(1, Math.min(99, progress.progress * 100));
            return {
              ...item,
              decodedFrameCount: Math.max(item.decodedFrameCount, progress.frame_count),
              decodedDecodeSignature: signature,
              decodeBusy: !progress.complete && !cancelled && !paused,
              decodeProgress: cancelled ? item.decodeProgress : progressPercent,
            };
          }),
        }));
        setAnalyzerRenderRequestEpoch((epoch) => epoch + 1);

        if (cancelled || paused) return;
        if (progressResults.every((progress) => progress.complete)) {
          traceAnalyzerPerformance(
            "background_native_decode",
            decodeStartedAt,
            `analyzers=${progressResults.length} frames=${progressResults.reduce((count, progress) => count + progress.frame_count, 0)}`,
          );
          return;
        }
        await new Promise<void>((resolve) => window.setTimeout(resolve, 16));
      }
    } catch (error) {
      const currentSession = sessionsRef.current.find((item) => item.id === sessionId);
      const currentCaptureIdentity = currentSession?.summary
        ? `${currentSession.summary.metadata.captured_at}:${currentSession.summary.metadata.sample_count}`
        : null;
      if (currentCaptureIdentity !== captureIdentity) return;
      const failedRequests = new Map(requests.filter((request) =>
        analyzerRequestSeq.current[`${sessionId}:${request.analyzer.id}`] === request.requestSeq,
      ).map((request) => [request.analyzer.id, request]));
      if (failedRequests.size === 0) return;
      updateSession(sessionId, (current) => ({
        ...current,
        analyzers: current.analyzers.map((item) => {
          const request = failedRequests.get(item.id);
          if (!request || getAnalyzerDecodeSignature(item, current.analyzers) !== request.signature) return item;
          return {
            ...item,
            decodeFailureKey: JSON.stringify([captureIdentity, request.signature]),
            decodeBusy: false,
            decodeProgress: 0,
            decodedFrameCount: 0,
            decodedFrames: [],
            decodedFramesComplete: false,
          };
        }),
        message: String(error),
      }));
    }
  }

  const analyzerDecodeSignature =
    activeSession?.analyzers
      .map((analyzer) => `${analyzer.id}:${getAnalyzerDecodeSignature(analyzer, activeSession?.analyzers)}`)
      .join("|") ?? "";

  const saleaeNativeBackgroundDecodeSignature =
    activeSession?.analyzers
      .flatMap((analyzer) => {
        const signature = getAnalyzerDecodeSignature(analyzer, activeSession?.analyzers);
        const captureIdentity = activeSession?.summary
          ? `${activeSession.summary.metadata.captured_at}:${activeSession.summary.metadata.sample_count}`
          : null;
        if (
          analyzer.decodeFailureKey === JSON.stringify([captureIdentity, signature]) ||
          analyzer.decoderBackend !== "saleae_native" ||
          analyzer.decodedFramesComplete ||
          analyzer.decodeBusy ||
          analyzer.decodeProgress >= 100 ||
          analyzer.decodedDecodeSignature !== signature ||
          analyzer.decodedFrameCount <= 0
        ) {
          return [];
        }
        return [`${analyzer.id}:${signature}:${analyzer.decodedFrameCount}:${analyzer.decodedFrames.length}`];
      })
      .join("|") ?? "";

  useEffect(() => {
    if (
      !activeSession?.summary ||
      activeSession.busy ||
      activeSession.analyzers.length === 0
    ) return;
    const timeout = window.setTimeout(() => {
      void handleDecodeAnalyzerBatch(
        activeSession.id,
        activeSession.analyzers.map((analyzer) => analyzer.id),
        true,
      );
    }, 20);
    return () => window.clearTimeout(timeout);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    activeSession?.id,
    activeSession?.busy,
    activeSession?.summary?.metadata.captured_at,
    activeSession?.summary?.metadata.sample_count,
    analyzerDecodeSignature,
  ]);

  useEffect(() => {
    if (
      !activeSession?.summary ||
      activeSession.busy ||
      graphViewportInteracting ||
      !saleaeNativeBackgroundDecodeSignature
    ) return;
    const analyzerIds = activeSession.analyzers.flatMap((analyzer) => {
      const signature = getAnalyzerDecodeSignature(analyzer, activeSession.analyzers);
      const captureIdentity = `${activeSession.summary!.metadata.captured_at}:${activeSession.summary!.metadata.sample_count}`;
      if (
        analyzer.decodeFailureKey === JSON.stringify([captureIdentity, signature]) ||
        analyzer.decoderBackend !== "saleae_native" ||
        analyzer.decodedFramesComplete ||
        analyzer.decodeBusy ||
        analyzer.decodeProgress >= 100 ||
        analyzer.decodedDecodeSignature !== signature ||
        analyzer.decodedFrameCount <= 0
      ) {
        return [];
      }
      return [analyzer.id];
    });
    if (analyzerIds.length === 0) return;
    const timeout = window.setTimeout(() => {
      void handleWarmSaleaeNativeAnalyzers(activeSession.id, analyzerIds);
    }, 650);
    return () => window.clearTimeout(timeout);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    activeSession?.id,
    activeSession?.busy,
    activeSession?.summary?.metadata.captured_at,
    activeSession?.summary?.metadata.sample_count,
    graphViewportInteracting,
    saleaeNativeBackgroundDecodeSignature,
  ]);

  async function handleCancel() {
    const targetId = captureSessionRef.current ?? activeSession?.id;
    if (targetId) {
      updateSession(targetId, (session) => ({ ...session, message: statusT("stoppingCapture") }));
    }
    try {
      await cancelCapture(targetId ?? undefined);
    } catch (error) {
      if (targetId) {
        updateSession(targetId, (session) => ({ ...session, message: String(error) }));
      }
    }
  }

  function waveformAnnotationTotalSamples() {
    return Math.max(1, activeSession?.summary?.metadata.sample_count ?? 0);
  }

  /** Graph-opened menus carry a sample; label-opened menus fall back to the view centre. */
  function waveformAnnotationAnchor(sample: number | undefined) {
    const session = activeSession;
    const fallback = Math.round(
      (session?.viewportStart ?? 0) + (session?.viewportSamples ?? 0) / 2,
    );
    return clampWaveformAnnotationSample(sample ?? fallback, waveformAnnotationTotalSamples());
  }

  function openWaveformAnnotationEditor(annotation: WaveformAnnotation, isNew: boolean) {
    if (editDisabledReason) return;
    const session = activeSession;
    if (!session) return;
    updateSession(session.id, (current) => ({
      ...current,
      annotationEditor: { annotation, isNew, snapshot: session.workbenchSnapshot },
      selectedAnnotationId: annotation.id,
    }));
  }

  function closeWaveformAnnotationEditor() {
    const session = activeSession;
    if (!session) return;
    updateSession(session.id, (current) => ({ ...current, annotationEditor: null }));
  }

  function addWaveformAnnotation(channelIndex: number, sample: number | undefined) {
    const session = activeSession;
    if (!session?.summary) return;
    if (session.busy) {
      updateSession(session.id, (current) => ({ ...current, message: annotationsT("busy") }));
      return;
    }
    const channelCount = Math.max(1, session.channelLabels.length);
    const channel = Math.max(0, Math.min(channelCount - 1, Math.round(channelIndex)));
    openWaveformAnnotationEditor(
      {
        channel,
        color: WAVEFORM_ANNOTATION_COLORS[channel % WAVEFORM_ANNOTATION_COLORS.length],
        id: nextWaveformAnnotationId(),
        note: "",
        sample: waveformAnnotationAnchor(sample),
        shape: "flag",
        title: annotationsT("defaultTitle"),
      },
      true,
    );
  }

  async function commitWaveformAnnotationOperations(session: UiSession, operations: AnnotationOperation[], snapshot = session.workbenchSnapshot): Promise<boolean> {
    if (editDisabledReason) {
      updateSession(session.id, (current) => ({ ...current, message: editDisabledReason }));
      return false;
    }
    if (!snapshot || session.busy) {
      updateSession(session.id, (current) => ({ ...current, message: annotationsT("syncPending") }));
      return false;
    }
    try {
      const result = await applyWorkbenchAnnotations(snapshot, operations);
      receiveWorkbenchResult(result);
      return true;
    } catch (error) {
      await refreshWorkbench(session.id);
      updateSession(session.id, (current) => ({ ...current, message: String(error) }));
      return false;
    }
  }

  async function changeTimingMarkers(sessionId: string, updater: (markers: UiTimingMarker[]) => UiTimingMarker[], expectedToken?: string) {
    const session = sessionsRef.current.find((s) => s.id === sessionId);
    if (!session) return;
    const next = updater(session.timingMarkers);
    const sessionRemote = remoteRuntimeForSession(sessionId);
    if (!hasWorkbenchRuntime() || (sessionRemote && !sessionRemote.controls(sessionId))) {
      if (sessionRemote) {
        localScratchpadSessionsRef.current.add(sessionId);
        setCollabVersion((v) => v + 1);
      }
      updateSession(sessionId, (s) => ({ ...s, timingMarkers: next }));
      return;
    }
    const snapshot = session.workbenchSnapshot;
    if (!snapshot || session.busy) { updateSession(sessionId, (s) => ({ ...s, message: annotationsT("syncPending") })); return; }
    if (expectedToken && expectedToken !== workbenchEditToken(snapshot)) {
      await refreshWorkbench(sessionId);
      updateSession(sessionId, (s) => ({ ...s, message: annotationsT("versionConflict") }));
      return;
    }
    try {
      const operations = timingMarkerOperations(snapshot, next);
      if (operations.length && !await commitWaveformAnnotationOperations(session, operations, snapshot)) return;
      // Selection, expansion and popups are independent of the committed semantics.
      const ui = new Map(next.map((m) => [m.id, m]));
      updateSession(sessionId, (s) => ({ ...s, timingMarkers: s.timingMarkers.map((m) => {
        const draft = ui.get(m.id);
        return draft ? { ...m, selected: draft.selected, graphPopupOpen: draft.graphPopupOpen, isExpanded: draft.isExpanded } : m;
      }) }));
    } catch (error) { updateSession(sessionId, (s) => ({ ...s, message: String(error) })); }
  }

  async function undoAnnotations(sessionId: string) {
    const sessionRemote = remoteRuntimeForSession(sessionId);
    if (editDisabledReason || (sessionRemote && !sessionRemote.controls(sessionId))) return;
    const session = sessionsRef.current.find((s) => s.id === sessionId);
    if (!session?.workbenchSnapshot?.undo_batch_id || session.busy) return;
    try { receiveWorkbenchResult(await undoWorkbenchAnnotations(session.workbenchSnapshot)); await refreshWorkbench(sessionId); }
    catch (error) { await refreshWorkbench(sessionId); updateSession(sessionId, (s) => ({ ...s, message: String(error) })); }
  }

  async function saveWaveformAnnotation(annotation: WaveformAnnotation) {
    const session = activeSession;
    if (!session) return;
    if (!annotation.title.trim()) return;
    const saved: WaveformAnnotation = {
      ...annotation,
      note: annotation.note.slice(0, WAVEFORM_ANNOTATION_NOTE_LIMIT),
      sample: clampWaveformAnnotationSample(annotation.sample, waveformAnnotationTotalSamples()),
      title: annotation.title.trim().slice(0, WAVEFORM_ANNOTATION_TITLE_LIMIT),
    };
    const sessionRemote = remoteRuntimeForSession(session.id);
    if (hasWorkbenchRuntime() && !(sessionRemote && !sessionRemote.controls(session.id))) {
      const snapshot = session.annotationEditor?.snapshot ?? session.workbenchSnapshot;
      const previous = snapshot?.annotations.find((a) => a.id === saved.id);
      const operation: AnnotationOperation = { op: previous ? "update" : "create", id: saved.id, annotation: waveformAnnotationInput(saved, previous) };
      if (!(await commitWaveformAnnotationOperations(session, [operation], snapshot))) return;
      updateSession(session.id, (current) => ({ ...current, annotationEditor: null, selectedAnnotationId: saved.id, message: annotationsT("saved") }));
      return;
    }
    if (sessionRemote) {
      localScratchpadSessionsRef.current.add(session.id);
      setCollabVersion((v) => v + 1);
    }
    updateSession(session.id, (current) => ({
      ...current,
      annotationEditor: null,
      message: annotationsT("saved"),
      selectedAnnotationId: saved.id,
      waveformAnnotations: current.waveformAnnotations.some((item) => item.id === saved.id)
        ? current.waveformAnnotations.map((item) => (item.id === saved.id ? saved : item))
        : [...current.waveformAnnotations, saved],
    }));
  }

  async function deleteWaveformAnnotation(id: string) {
    const session = activeSession;
    if (!session) return;
    const sessionRemote = remoteRuntimeForSession(session.id);
    if (hasWorkbenchRuntime() && !(sessionRemote && !sessionRemote.controls(session.id))) {
      const snapshot = session.annotationEditor?.annotation.id === id ? session.annotationEditor.snapshot : session.workbenchSnapshot;
      if (!(await commitWaveformAnnotationOperations(session, [{ op: "delete", id }], snapshot))) return;
      updateSession(session.id, (current) => ({ ...current, annotationEditor: current.annotationEditor?.annotation.id === id ? null : current.annotationEditor,
        selectedAnnotationId: current.selectedAnnotationId === id ? null : current.selectedAnnotationId, message: annotationsT("deleted") }));
      return;
    }
    if (sessionRemote) {
      localScratchpadSessionsRef.current.add(session.id);
      setCollabVersion((v) => v + 1);
    }
    updateSession(session.id, (current) => ({
      ...current,
      annotationEditor: current.annotationEditor?.annotation.id === id ? null : current.annotationEditor,
      message: annotationsT("deleted"),
      selectedAnnotationId: current.selectedAnnotationId === id ? null : current.selectedAnnotationId,
      waveformAnnotations: current.waveformAnnotations.filter((item) => item.id !== id),
    }));
  }

  function selectWaveformAnnotation(id: string | null) {
    const session = activeSession;
    if (!session) return;
    updateSession(session.id, (current) =>
      current.selectedAnnotationId === id ? current : { ...current, selectedAnnotationId: id },
    );
  }

  async function moveWaveformAnnotation(id: string, sample: number, token?: string) {
    const session = activeSession;
    if (!session || session.busy) return;
    const clamped = clampWaveformAnnotationSample(sample, waveformAnnotationTotalSamples());
    const sessionRemote = remoteRuntimeForSession(session.id);
    if (hasWorkbenchRuntime() && !(sessionRemote && !sessionRemote.controls(session.id))) {
      if (token && token !== workbenchEditToken(session.workbenchSnapshot)) {
        await refreshWorkbench(session.id);
        updateSession(session.id, (s) => ({ ...s, message: annotationsT("versionConflict") }));
        return;
      }
      const annotation = session.waveformAnnotations.find((a) => a.id === id);
      if (!annotation) return;
      await commitWaveformAnnotationOperations(session, [{ op: "update", id,
        annotation: waveformAnnotationInput({ ...annotation, sample: clamped }, session.workbenchSnapshot?.annotations.find((a) => a.id === id)) }]);
      return;
    }
    if (sessionRemote) {
      localScratchpadSessionsRef.current.add(session.id);
      setCollabVersion((v) => v + 1);
    }
    updateSession(session.id, (current) => ({
      ...current,
      waveformAnnotations: current.waveformAnnotations.map((item) =>
        item.id === id ? { ...item, sample: clamped } : item,
      ),
    }));
  }

  async function loadCaptureIntoSession(opened: OpenCaptureResult, targetSession?: UiSession, sourcePath?: string) {
    const { summary, saleae_session: saleaeSession } = opened;
    const target =
      targetSession ??
      (activeSession && !activeSession.summary
        ? activeSession
        : createSession(summary.metadata.source_device || selectedDevice, activeSession ?? undefined));
    const labels = channelLabelsForCount(summary.metadata.channel_count, summary.metadata.labels);
    const enabledChannels = metadataEnabledChannels(summary.metadata);
    const initialViewport = initialCaptureViewport(summary);
    const restoredAnalyzers = saleaeSession?.analyzers.reduce<UiAnalyzerInstance[]>(
      (analyzers, metadata) => [...analyzers, restoreSaleaeAnalyzer(metadata, analyzers)],
      [],
    );
    updateSession(target.id, (session) => ({
      ...session,
      name: captureNameFromSavedPath(sourcePath ?? "") || saleaeSession?.name.trim() || session.name,
      sourcePath: sourcePath ?? session.sourcePath ?? null,
      readOnly: true,
      notes: saleaeSession?.notes ?? session.notes,
      selectedDevice: summary.metadata.source_device || session.selectedDevice,
      settings: {
        ...session.settings,
        device_id: summary.metadata.source_device || session.selectedDevice,
        sample_rate_hz: summary.metadata.sample_rate_hz,
        channel_count: summary.metadata.channel_count,
        enabled_channels: enabledChannels,
      },
      deviceSettings: {
        ...session.deviceSettings,
        digitalChannels: digitalChannelsForMetadata(summary.metadata),
        triggerChannel: enabledChannels.includes(session.deviceSettings.triggerChannel)
          ? session.deviceSettings.triggerChannel
          : (enabledChannels[0] ?? 0),
      },
      hiddenDigitalChannels: makeHiddenDigitalChannels(),
      channelLabels: labels,
      cursorState: defaultCursorState(summary.metadata.sample_count, summary.metadata.channel_count),
      rangePlacement: null,
      timingMarkerPlacement: null,
      selectedAnnotationId: null,
      waveformAnnotations: normalizeWaveformAnnotations(
        saleaeSession?.user_annotations,
        summary.metadata.sample_count,
        summary.metadata.channel_count,
      ),
      workbenchSnapshot: null,
      annotationEditor: null,
      summary: summaryWithLabels(summary, labels),
      tile: null,
      ...initialViewport,
      analyzers:
        restoredAnalyzers ??
        session.analyzers.map((analyzer) => ({
          ...analyzer,
          protocolBubbles: [],
          decodedFrameCount: 0,
          decodedFrames: [],
          decodedFramesComplete: false,
          decodedDecodeSignature: null,
          previousFrame: null,
          nextFrame: null,
          renderedTracks: [],
          renderedViewport: null,
          renderedDecodeSignature: null,
          renderBusy: false,
          renderProgress: 0,
          decodeBusy: false,
          decodeProgress: 0,
          highlightedFrameIndex: null,
        })),
      message:
        restoredAnalyzers && restoredAnalyzers.length > 0
          ? statusT("captureOpenedWithAnalyzers", { count: restoredAnalyzers.length })
          : statusT("captureOpened"),
    }));
    setActiveSessionId(target.id);
  }

  async function importBrowserCapture(file?: File) {
    if (!remote) return;
    try {
      if (editDisabledReason) throw new Error(editDisabledReason);
      const selectedFile = file ?? await pickBrowserCapture();
      if (!selectedFile) return;
      const opened = await remote.import(selectedFile);
      const session = makeSession(opened.session_id, selectedFile.name, opened.summary.metadata.source_device, activeSession ?? undefined);
      setSessions((current) => current.some((old) => old.id === session.id) ? current : [...current, session]);
      await loadCaptureIntoSession(opened, session, selectedFile.name);
    } catch (error) {
      if (activeSession) updateSession(activeSession.id, (session) => ({ ...session, message: String(error) }));
      else setStartupMessage(String(error));
    }
  }

  async function openCaptureFromPath(path: string) {
    let target: UiSession | null = null;
    try {
      target =
        activeSession && !activeSession.summary
          ? activeSession
          : createSession(selectedDevice, activeSession ?? undefined);
      const opened = await openCapture(target.id, path);
      await loadCaptureIntoSession(opened, target, path);
    } catch (error) {
      try {
        target ??=
          activeSession && !activeSession.summary
            ? activeSession
            : createSession(selectedDevice, activeSession ?? undefined);
        const opened = await openCapture(target.id, "preview");
        await loadCaptureIntoSession(opened, target, path);
        updateSession(target.id, (session) => ({ ...session, message: statusT("previewCaptureLoaded") }));
      } catch {
        if (activeSession) {
          updateSession(activeSession.id, (session) => ({ ...session, message: String(error) }));
        } else {
          setStartupMessage(String(error));
        }
      }
    }
  }

  async function handleOpen() {
    if (remote) {
      await importBrowserCapture();
      return;
    }
    try {
      const path = await openDialog({
        multiple: false,
        filters: [{ name: "Logic Capture", extensions: [...OPEN_CAPTURE_EXTENSIONS] }],
      });
      if (typeof path !== "string") return;
      await openCaptureFromPath(path);
    } catch (error) {
      if (activeSession) {
        updateSession(activeSession.id, (session) => ({ ...session, message: String(error) }));
      } else {
        setStartupMessage(String(error));
      }
    }
  }

  function sessionMetadataPayload(session: UiSession) {
    return {
      name: session.name,
      notes: session.notes,
      analyzers: session.analyzers.map((analyzer) => saleaeAnalyzerMetadata(analyzer, session.analyzers)),
      user_annotations: session.waveformAnnotations,
    };
  }

  async function writeCaptureByExtension(
    session: UiSession,
    outputPath: string,
    extension: "sigcap" | "sal" | "sr" | "vcd" | "pxl",
  ) {
    if (extension === "sr" || extension === "vcd") {
      await exportCapture(session.id, outputPath, extension === "sr" ? "Sr" : "Vcd");
    } else {
      await saveCapture(session.id, outputPath, sessionMetadataPayload(session));
    }
  }

  async function handleSave() {
    if (!activeSession?.summary || activeSession.busy) return;
    if (activeRemote && !isTauriRuntime()) {
      if (activeRemoteOnline) setSaveSessionId(activeSession.id);
      return;
    }
    if (activeRemote && !activeRemoteOnline) return;
    try {
      if (isWebUsbRuntime()) {
        await saveCapture(activeSession.id, "");
        updateSession(activeSession.id, (session) => ({ ...session, message: statusT("captureSaved") }));
        return;
      }
      const defaultPath = defaultSavePathFor(activeSession.name, "sigcap");
      const path = await saveDialog({
        defaultPath,
        filters: [
          { name: "SigPilot Capture", extensions: ["sigcap"] },
          { name: "Saleae Logic 2", extensions: ["sal"] },
          { name: "PulseView / sigrok", extensions: ["sr"] },
          { name: "GTKWave / VCD", extensions: ["vcd"] },
          { name: "SigPilot Legacy Project", extensions: ["pxl"] },
        ],
      });
      if (path) await saveSessionToPath(activeSession, path);
    } catch (error) {
      updateSession(activeSession.id, (session) => ({ ...session, message: String(error) }));
    }
  }

  async function handleExportCompatibleFormat(format: CompatibleExportFormat) {
    setExportMenuOpen(false);
    if (!activeSession?.summary || activeSession.busy) return;
    if (activeRemote && !isTauriRuntime()) {
      if (activeRemoteOnline) setSaveSessionId(activeSession.id);
      return;
    }
    if (activeRemote && !activeRemoteOnline) return;
    const filterMeta: Record<CompatibleExportFormat, { name: string; statusKey: string }> = {
      sal: { name: "Saleae Logic 2", statusKey: "salExported" },
      sr: { name: "PulseView / sigrok", statusKey: "sigrokExported" },
      vcd: { name: "GTKWave / VCD", statusKey: "vcdExported" },
    };
    try {
      const path = await saveDialog({
        defaultPath: defaultSavePathFor(activeSession.name, format),
        filters: [{ name: filterMeta[format].name, extensions: [format] }],
      });
      if (!path) return;
      const { outputPath } = normalizeSaveOutputPath(path, format);
      await writeCaptureByExtension(activeSession, outputPath, format);
      const message = statusT(filterMeta[format].statusKey);
      updateSession(activeSession.id, (session) => ({ ...session, message }));
      showToast(message, outputPath, "success");
    } catch (error) {
      const errText = String(error);
      updateSession(activeSession.id, (session) => ({ ...session, message: errText }));
      showToast(statusT("exportFailed"), errText, "error");
    }
  }

  async function saveSessionToPath(session: UiSession, path: string) {
    try {
      const { extension, outputPath } = normalizeSaveOutputPath(path, "sigcap");
      await writeCaptureByExtension(session, outputPath, extension);
      const savedName =
        extension !== "sr" && extension !== "vcd" && preferences.renameTabToSavedCapture && !editDisabledReason
          ? captureNameFromSavedPath(outputPath)
          : null;
      const statusMessage =
        extension === "sr"
          ? statusT("sigrokExported")
          : extension === "vcd"
            ? statusT("vcdExported")
            : extension === "sal"
              ? statusT("salExported")
              : statusT("captureSaved");

      // Optional persistent companion fork on `.sigcap` save (desktop only).
      let finalMessage = statusMessage;
      if (!remote && extension === "sigcap") {
        const companionFormat = preferences.companionExportFormat;
        const primaryName = fileNameFromPath(outputPath);
        if (companionFormat !== "none") {
          const siblingPath = companionPathFor(outputPath, companionFormat);
          const siblingName = fileNameFromPath(siblingPath);
          try {
            await writeCaptureByExtension(session, siblingPath, companionFormat);
            finalMessage = statusT("captureSavedWithCompanion", {
              name: primaryName,
              companion: siblingName,
            });
            showToast(finalMessage, `${outputPath}\n${siblingPath}`, "success");
          } catch (companionError) {
            finalMessage = statusT("companionExportFailed", { error: String(companionError) });
            showToast(statusT("captureSavedHeading", { name: primaryName }), finalMessage, "error");
          }
        } else {
          const openedExt = captureExtensionFromPath(session.sourcePath);
          const openedFromExternal = Boolean(openedExt && openedExt !== "sigcap" && openedExt !== "pxl");
          const siblingSalPath = companionPathFor(outputPath, "sal");
          showScreenshotNotification({
            heading: statusT("captureSavedHeading", { name: primaryName }),
            body: openedFromExternal ? statusT("externalSavePreservesMetaHint") : outputPath,
            type: "success",
            actions: [
              {
                label: t("forkSalCopyAction"),
                primary: true,
                onClick: () => {
                  void writeCaptureByExtension(session, siblingSalPath, "sal")
                    .then(() => {
                      updateSession(session.id, (current) => ({ ...current, message: statusT("salExported") }));
                      showToast(statusT("salCopySavedHeading"), siblingSalPath, "success");
                    })
                    .catch((forkError) => {
                      showToast(statusT("exportFailed"), String(forkError), "error");
                    });
                },
              },
              {
                label: t("exportOtherFormatAction"),
                onClick: () => {
                  setScreenshotNotification(null);
                  setExportMenuOpen(true);
                },
              },
            ],
          });
        }
      }

      updateSession(session.id, (current) => ({
        ...current,
        name: savedName || current.name,
        sourcePath: extension === "sigcap" || extension === "pxl" ? outputPath : current.sourcePath,
        message: finalMessage,
      }));
    } catch (error) {
      updateSession(session.id, (session) => ({ ...session, message: String(error) }));
    }
  }

  async function handleRequestWebUsbDevice() {
    try {
      const device = await requestWebUsbDevice();
      await refreshDevices();
      setDraftSelectedDevice(device.id);
      createSession(device.id);
      setSelectedPanel("devices");
      setStartupMessage(`${device.label} · WebUSB ready`);
    } catch (error) {
      await refreshDevices();
      setStartupMessage(String(error));
    }
  }

  /**
   * The primary way a user shares logs: one click, then paste into the report.
   *
   * Choosing a path and then hunting the file down in a file manager is the
   * part everyone skips, and an unshared log is a log that never gets used. So
   * this puts one archive of the log files on the clipboard, ready to paste as
   * an attachment.
   *
   * One archive, not one clipboard item per file: the retained files are one
   * per *launch*, so listing them separately handed the user five attachments
   * from five different runs and left them to guess which one described the
   * failure.
   */
  async function handleCopyLogFiles() {
    try {
      const copied = await copyLogFiles(formatLogEntries(logSnapshot()));
      showToast(
        statusT("logFilesCopied", { count: copied.files.length }),
        `${copied.name} · ${formatBytes(copied.bytes)} · ${statusT("logFilesCopiedHint")}`,
        "success",
      );
    } catch (error) {
      showToast(statusT("logsFailed"), String(error), "error");
    }
  }

  /** Secondary: the same content as text, capped so it stays pasteable. */
  async function handleCopyLogs() {
    try {
      const bundle = await readDiagnostics(formatLogEntries(logSnapshot()), LOG_TEXT_BYTES);
      await writeText(bundle);
      showToast(statusT("logsCopied"), statusT("logsCopiedHint"), "success");
    } catch (error) {
      showToast(statusT("logsFailed"), String(error), "error");
    }
  }

  /** Secondary: a file, for report trackers that want an attachment. */
  async function handleSaveLogs() {
    const path = await saveDialog({
      defaultPath: `sigpilot-diagnostics-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")}.log`,
      filters: [{ name: "Log", extensions: ["log", "txt"] }],
    });
    if (!path) return;
    try {
      await exportLogs(path, formatLogEntries(logSnapshot()));
      showToast(statusT("logsSaved"), path, "success");
    } catch (error) {
      showToast(statusT("logsFailed"), String(error), "error");
    }
  }

  async function handleClearLogs() {
    try {
      await clearLogs();
      showToast(statusT("logsCleared"), statusT("logsClearedHint"), "success");
    } catch (error) {
      showToast(statusT("logsFailed"), String(error), "error");
    }
  }

  function setSelectedDeviceForActive(deviceId: string) {
    setDraftSelectedDevice(deviceId);
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const bufferSizeMb = defaultBufferSizeMb(deviceId);
      const nextSettings = clampCaptureSettingsToCapabilities(
        {
          ...session.settings,
          buffer_size_mb: bufferSizeMb,
          device_id: deviceId,
        },
        capabilitiesForDevice(deviceId),
      );
      const channelCountChanged = nextSettings.channel_count !== session.settings.channel_count;
      const digitalChannels = channelCountChanged
        ? makeDigitalChannels(nextSettings.channel_count)
        : session.deviceSettings.digitalChannels;
      return {
        ...session,
        channelLabels: channelCountChanged
          ? channelLabelsForCount(nextSettings.channel_count, session.channelLabels)
          : session.channelLabels,
        deviceSettings: {
          ...session.deviceSettings,
          analogChannels: analogChannelsForDevice(
            deviceId,
            session.deviceSettings.analogChannels,
            session.selectedDevice === deviceId,
            capabilitiesForDevice(deviceId),
          ),
          bufferSizeMb,
          digitalChannels,
          pwmEffectiveDutyPercent: null,
          pwmEffectiveFrequencyHz: null,
          triggerChannel: Math.min(session.deviceSettings.triggerChannel, Math.max(0, nextSettings.channel_count - 1)),
        },
        selectedDevice: deviceId,
        settings: {
          ...nextSettings,
          enabled_channels: enabledChannelIndexes(digitalChannels, nextSettings.channel_count),
        },
      };
    });
  }

  function updateActiveSettings(patch: Partial<CaptureSettings>) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const nextSettings = clampCaptureSettingsToCapabilities(
        { ...session.settings, ...patch },
        capabilitiesForDevice(patch.device_id ?? session.selectedDevice),
      );
      const channelCountChanged = nextSettings.channel_count !== session.settings.channel_count;
      return {
        ...session,
        channelLabels: channelCountChanged
          ? channelLabelsForCount(nextSettings.channel_count, session.channelLabels)
          : session.channelLabels,
        deviceSettings: {
          ...session.deviceSettings,
          triggerChannel: Math.min(session.deviceSettings.triggerChannel, Math.max(0, nextSettings.channel_count - 1)),
        },
        settings: nextSettings,
      };
    });
  }

  function renameChannelLabel(channelIndex: number, name: string) {
    if (!activeSession) return;
    const nextName = name.trim() || `D${channelIndex}`;
    updateSession(activeSession.id, (session) => {
      const count = session.summary?.metadata.channel_count ?? session.settings.channel_count;
      const labels = channelLabelsForCount(count, session.channelLabels);
      labels[channelIndex] = nextName;
      return {
        ...session,
        channelLabels: labels,
        summary: session.summary ? summaryWithLabels(session.summary, labels) : session.summary,
        tile: session.tile
          ? {
              ...session.tile,
              channels: session.tile.channels.map((channel) =>
                channel.channel === channelIndex ? { ...channel, label: nextName } : channel,
              ),
            }
          : session.tile,
        message: `D${channelIndex} renamed to ${nextName}`,
      };
    });
  }

  function setChannelEnabled(channelIndex: number, enabled: boolean) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const digitalChannels = [...session.deviceSettings.digitalChannels];
      const hiddenDigitalChannels = makeHiddenDigitalChannels(session.hiddenDigitalChannels);
      while (digitalChannels.length <= channelIndex) digitalChannels.push(false);
      digitalChannels[channelIndex] = enabled;
      hiddenDigitalChannels[channelIndex] = false;
      const highestEnabled = highestEnabledDigitalChannel(digitalChannels);
      const channelCount = Math.max(1, highestEnabled + 1);
      const enabledChannels = enabledChannelIndexes(digitalChannels, channelCount);
      return {
        ...session,
        channelLabels: channelLabelsForCount(channelCount, session.channelLabels),
        settings: {
          ...session.settings,
          channel_count: channelCount,
          enabled_channels: enabledChannels,
        },
        deviceSettings: {
          ...session.deviceSettings,
          digitalChannels,
          triggerChannel: enabledChannels.includes(session.deviceSettings.triggerChannel)
            ? session.deviceSettings.triggerChannel
            : (enabledChannels[0] ?? 0),
        },
        hiddenDigitalChannels,
        message: `D${channelIndex} ${digitalChannels[channelIndex] ? "shown and enabled" : "hidden and disabled"}`,
      };
    });
  }

  function hideChannelRow(channelIndex: number) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const hiddenDigitalChannels = makeHiddenDigitalChannels(session.hiddenDigitalChannels);
      hiddenDigitalChannels[channelIndex] = true;
      return {
        ...session,
        hiddenDigitalChannels,
        message: `D${channelIndex} hidden`,
      };
    });
  }

  function toggleChannelRowVisibility(channelIndex: number) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const hiddenDigitalChannels = makeHiddenDigitalChannels(session.hiddenDigitalChannels);
      hiddenDigitalChannels[channelIndex] = !hiddenDigitalChannels[channelIndex];
      return {
        ...session,
        hiddenDigitalChannels,
        message: `D${channelIndex} ${hiddenDigitalChannels[channelIndex] ? "hidden" : "shown"}`,
      };
    });
  }

  function showAllChannelRows() {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => ({
      ...session,
      hiddenDigitalChannels: makeHiddenDigitalChannels(),
      message: statusT("allChannelsShown"),
    }));
  }

  function resetChannelNames() {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const count = Math.max(32, captureChannelLimit(session), session.channelLabels.length);
      const labels = Array.from({ length: count }, (_, index) => `D${index}`);
      return {
        ...session,
        channelLabels: labels,
        summary: session.summary ? summaryWithLabels(session.summary, labels) : session.summary,
        tile: session.tile
          ? {
              ...session.tile,
              channels: session.tile.channels.map((channel) => ({
                ...channel,
                label: labels[channel.channel] ?? `D${channel.channel}`,
              })),
            }
          : session.tile,
        message: statusT("channelNamesReset"),
      };
    });
  }

  function freezeVisibleRowHeights(session: UiSession) {
    const channelHeights = makeSaleaeDigitalRowHeights(32, session.channelHeights);
    const analogChannels = cloneAnalogChannels(session.deviceSettings.analogChannels);
    if (!session.manualChannelLayout) {
      visibleChannelIndexes.forEach((channel, index) => {
        channelHeights[channel] = visibleChannelHeights[index] ?? channelHeights[channel];
      });
      visibleAnalogChannelEntries.forEach(({ index }, row) => {
        analogChannels[index].height = visibleAnalogRowHeights[row] ?? analogChannels[index].height;
      });
    }
    return { channelHeights, deviceSettings: { ...session.deviceSettings, analogChannels } };
  }

  function setChannelHeight(channelIndex: number, height: number) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const frozen = freezeVisibleRowHeights(session);
      const channelHeights = frozen.channelHeights;
      channelHeights[channelIndex] = Math.max(SALEAE_DIGITAL_ROW_V2_MIN_HEIGHT_PX, height);
      return {
        ...session,
        ...frozen,
        channelHeights,
        manualChannelLayout: true,
      };
    });
  }

  function updateAnalogChannel(channelIndex: number, patch: Partial<UiAnalogChannelSettings>) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const frozen = freezeVisibleRowHeights(session);
      const analogChannels = frozen.deviceSettings.analogChannels;
      const current = analogChannels[channelIndex];
      if (!current) return session;
      analogChannels[channelIndex] = {
        ...current,
        ...patch,
        height: Math.max(ANALOG_ROW_MIN_HEIGHT_PX, patch.height ?? current.height),
        rangeVolts: Math.max(ANALOG_VIEW_RANGE_MIN_VOLTS, patch.rangeVolts ?? current.rangeVolts),
        viewRangeVolts: Math.max(
          ANALOG_VIEW_RANGE_MIN_VOLTS,
          patch.viewRangeVolts ?? current.viewRangeVolts,
        ),
      };
      return {
        ...session,
        ...(patch.height !== undefined ? { ...frozen, manualChannelLayout: true } : {}),
        deviceSettings: { ...session.deviceSettings, analogChannels },
      };
    });
  }

  function reorderVisibleChannels(sourceIndex: number, destinationIndex: number) {
    if (!activeSession || sourceIndex === destinationIndex) return;
    updateSession(activeSession.id, (session) => {
      const visibleChannels = visibleDigitalChannelIndexes(session);
      if (
        sourceIndex < 0 ||
        sourceIndex >= visibleChannels.length ||
        destinationIndex < 0 ||
        destinationIndex >= visibleChannels.length
      ) {
        return session;
      }

      const nextVisibleChannels = [...visibleChannels];
      const [sourceChannel] = nextVisibleChannels.splice(sourceIndex, 1);
      nextVisibleChannels.splice(destinationIndex, 0, sourceChannel);

      const visibleSet = new Set(visibleChannels);
      let nextVisibleIndex = 0;
      const nextOrder = channelOrderForCount(32, session.channelOrder).map((channel) =>
        visibleSet.has(channel) ? nextVisibleChannels[nextVisibleIndex++] : channel,
      );
      return {
        ...session,
        channelOrder: nextOrder,
        message: (session.channelLabels[sourceChannel] ?? `D${sourceChannel}`) + " moved",
      };
    });
  }

  function beginChannelReorder() {
    setEditingChannel(null);
    setChannelContextMenu(null);
    setChannelReorderActive(true);
  }

  function finishChannelReorder(result: DropResult) {
    setChannelReorderActive(false);
    if (!result.destination) return;
    reorderVisibleChannels(result.source.index, result.destination.index);
  }

  function matchAllDigitalChannelHeights(channelIndex: number) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const frozen = freezeVisibleRowHeights(session);
      const channelHeights = frozen.channelHeights;
      const sourceHeight =
        channelHeights[channelIndex] ??
        visibleChannelHeights[visibleChannelIndexes.indexOf(channelIndex)] ??
        SALEAE_DEFAULT_DIGITAL_ROW_HEIGHT_PX;
      session.deviceSettings.digitalChannels.forEach((enabled, index) => {
        if (enabled) channelHeights[index] = sourceHeight;
      });
      return {
        ...session,
        ...frozen,
        channelHeights,
        manualChannelLayout: true,
        message: statusT("channelHeightsMatched"),
      };
    });
  }

  function fitAllRowsToWindowHeight() {
    if (!activeSession) return;
    const scroller = graphScrollerRef.current;
    if (scroller) {
      setGraphViewportHeight(Math.max(0, Math.floor(scroller.clientHeight)));
      scroller.scrollTop = 0;
    }
    updateSession(activeSession.id, (session) => ({
      ...session,
      manualChannelLayout: false,
      graphScrollTop: 0,
      message: statusT("rowsFitToWindow"),
    }));
  }

  function toggleAutoLayout() {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => {
      const autoLayout = session.manualChannelLayout;
      return {
        ...session,
        ...(!autoLayout ? freezeVisibleRowHeights(session) : {}),
        manualChannelLayout: !autoLayout,
        message: autoLayout ? "Auto Layout enabled" : "Auto Layout disabled",
      };
    });
  }

  function toggleInteractiveMeasurement() {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => ({
      ...session,
      showInteractiveMeasurement: !session.showInteractiveMeasurement,
      message: `Interactive measurement ${session.showInteractiveMeasurement ? "hidden" : "shown"}`,
    }));
  }

  function previewChannelTrim(mode: ChannelDeleteDataMode) {
    const menu = channelContextMenu;
    if (trimDisabledReason || !activeSession?.summary || !menu) return;

    const total = activeSession.summary.metadata.sample_count;
    const range = resolveChannelTrimRange({
      clickedSample: menu.sample,
      mode,
      totalSamples: total,
      viewportSamples: activeSession.viewportSamples,
      viewportStart: activeSession.viewportStart,
    });
    if (!range) return;

    setChannelContextMenu(null);
    setPendingChannelTrim({
      mode,
      range,
      sessionId: activeSession.id,
    });
    updateSession(activeSession.id, (session) => ({
      ...session,
      message: statusT("reviewBeforeDelete"),
    }));

    if (mode === "offscreen") {
      const preservedSamples = Math.max(1, range.trimEnd - range.trimStart);
      const padding = preservedSamples * 0.2;
      const targetStart = Math.max(0, range.trimStart - padding);
      const targetEnd = Math.min(total, range.trimEnd + padding);
      stepViewport(
        activeSession.id,
        {
          duration_ms: zoomAnimationDurationMs(),
          kind: "animate_to",
          samples: targetEnd - targetStart,
          start_sample: targetStart,
        },
        targetStart,
        targetEnd - targetStart,
      );
      return;
    }

    const anchor = mode === "before" ? range.trimStart : range.trimEnd;
    const liveTrimView = readFrameState(activeSession.id)?.view;
    const trimStart = liveTrimView?.start_sample ?? activeSession.viewportStart;
    const trimSamples = liveTrimView?.samples ?? activeSession.viewportSamples;
    if (anchor < trimStart || anchor > trimStart + trimSamples) {
      stepViewport(
        activeSession.id,
        {
          duration_ms: zoomAnimationDurationMs(),
          kind: "animate_to",
          samples: trimSamples,
          start_sample: anchor - trimSamples / 2,
        },
        anchor - trimSamples / 2,
        trimSamples,
      );
    }
  }

  async function confirmPendingChannelTrim() {
    const pending = pendingChannelTrim;
    if (!pending) return;
    const session = sessionsRef.current.find((item) => item.id === pending.sessionId);
    if (!session?.summary) {
      setPendingChannelTrim(null);
      return;
    }

    setPendingChannelTrim(null);
    updateSession(pending.sessionId, (current) => ({
      ...current,
      message: statusT("deletingData"),
    }));
    try {
      const nextSummary = await trimCapture(pending.sessionId, {
        trim_before_sample: pending.range.trimStart,
        trim_after_sample: pending.range.trimEnd,
      });
      updateSession(pending.sessionId, (current) =>
        applyTrimmedCapture(current, nextSummary, pending.range.trimStart, pending.mode),
      );
    } catch (error) {
      updateSession(pending.sessionId, (current) => ({ ...current, message: String(error) }));
    }
  }

  function cancelPendingChannelTrim() {
    setPendingChannelTrim(null);
    if (activeSession) {
      updateSession(activeSession.id, (session) => ({ ...session, message: statusT("deleteDataCanceled") }));
    }
  }

  function takeContextScreenshot(target: "channel" | "window") {
    if (!activeSession || screenshotInProgressRef.current) return;

    let rect: ScreenshotCaptureRect | undefined;
    if (target === "channel") {
      const menu = channelContextMenu ?? channelContextMenuSnapshotRef.current;
      if (!menu) return;
      const rowIndex = visibleChannelIndexes.indexOf(menu.channelIndex);
      if (rowIndex < 0) return;
      rect = resolveChannelScreenshotRect(menu.channelIndex, rowIndex, {
        analyzerInset: visibleAnalyzerInsets[rowIndex] ?? 0,
        fallbackHeight: visibleChannelHeights[rowIndex] ?? SALEAE_DEFAULT_DIGITAL_ROW_HEIGHT_PX,
        fallbackTop: visibleChannelLayouts[rowIndex]?.outerTop,
      }) ?? undefined;
      if (!rect) return;
    } else {
      const root = document.querySelector<HTMLElement>(".logic-root");
      const rootRect = root?.getBoundingClientRect();
      if (rootRect) {
        rect = {
          x: rootRect.left,
          y: rootRect.top,
          width: rootRect.width,
          height: rootRect.height,
        };
      }
    }

    const sessionId = activeSession.id;
    const sessionName = activeSession.name;
    const device = devices.find((item) => item.id === activeSession.selectedDevice);
    const connectedDeviceName = device?.profile_model || device?.product || device?.label;
    const settings = { ...screenshotSettings };
    const captureRect = rect;
    setChannelContextMenu(null);
    channelContextMenuSnapshotRef.current = null;
    if (captureRect) showScreenshotCaptureFeedback(captureRect, target, SCREENSHOT_FEEDBACK_VISIBLE_MS);
    screenshotInProgressRef.current = true;
    window.setTimeout(() => {
      void takeScreenshot({
        connectedDeviceName,
        rect: target === "channel" ? captureRect : undefined,
        sessionName,
        settings,
      })
        .then((result) => {
          if (result.filePath) {
            setScreenshotSettings((current) => ({ ...current, filePath: result.filePath }));
          }
          if (result.message) {
            updateSession(sessionId, (session) => ({ ...session, message: result.message ?? session.message }));
            showScreenshotNotification({
              body: screenshotNotificationBody(result.message),
              heading: statusT("screenshotTaken"),
              type: "success",
            });
          }
        })
        .catch((error) => {
          const errorMessage = statusT("screenshotFailed", { error: String(error) });
          updateSession(sessionId, (session) => ({ ...session, message: errorMessage }));
          showScreenshotNotification({
            body: statusT("screenshotErrorBody"),
            heading: statusT("screenshotError"),
            type: "error",
          });
        })
        .finally(() => {
          screenshotInProgressRef.current = false;
        });
    }, target === "window" ? SCREENSHOT_WINDOW_CONTEXT_MENU_CLOSE_DELAY_MS : SCREENSHOT_CONTEXT_MENU_CLOSE_DELAY_MS);
  }

  function showScreenshotNotification(notification: Omit<ScreenshotNotification, "id">) {
    setScreenshotNotification({
      ...notification,
      id: Date.now(),
    });
  }

  /**
   * Transient confirmation for an action with no other visible result.
   *
   * The status line is the wrong place for this: it reads
   * `activeSession.message ?? startupMessage`, so once a session is open it
   * never shows `startupMessage` at all — a failure or a "copied" would be
   * silently dropped, which is exactly what a user cannot act on.
   */
  function showToast(heading: string, body: string, type: "error" | "success") {
    showScreenshotNotification({ body, heading, type });
  }

  function setScreenshotDestination(destination: ScreenshotDestination) {
    setScreenshotSettings((current) => ({ ...current, destination }));
  }

  function handleGraphScroll(event: ReactUIEvent<HTMLDivElement>) {
    if (!activeSession) return;
    pendingGraphScrollRef.current = {
      sessionId: activeSession.id,
      scrollTop: event.currentTarget.scrollTop,
    };
    if (graphScrollFrameRef.current !== null) return;
    graphScrollFrameRef.current = window.requestAnimationFrame(() => {
      graphScrollFrameRef.current = null;
      const pending = pendingGraphScrollRef.current;
      pendingGraphScrollRef.current = null;
      if (!pending) return;
      updateSession(pending.sessionId, (session) => ({
        ...session,
        graphScrollTop: pending.scrollTop,
      }));
    });
  }

  function setTriggerChannel(channelIndex: number) {
    if (!activeSession) return;
    updateSession(activeSession.id, (session) => ({
      ...session,
      deviceSettings: {
        ...session.deviceSettings,
        captureMode: "Trigger",
        triggerChannel: channelIndex,
      },
      message: `D${channelIndex} selected as trigger channel`,
    }));
    openSidebarPanel("devices");
  }

  function addAnalyzerForChannel(channelIndex: number) {
    if (!activeSession) return;
    setAnalyzerInEdit({
      analyzer: createAnalyzerInstance("Async Serial", activeSession.analyzers, channelIndex, "sigrok_native"),
      isNew: true,
      sessionId: activeSession.id,
      workbenchSnapshot: activeSession.workbenchSnapshot,
    });
  }

  function beginAddAnalyzer(
    name: string,
    channelIndex?: number,
    decoderBackend: DecoderBackendKind = "sigrok_native",
    catalogItem?: SigrokDecoderCatalogItem | null,
  ) {
    if (editDisabledReason || catalogItem?.runner_status === "remote_unavailable" || !activeSession) return;
    const firstEnabledChannel = activeSession.deviceSettings.digitalChannels.findIndex(Boolean);
    const startChannel = channelIndex ?? Math.max(0, firstEnabledChannel);
    setAnalyzerInEdit({
      analyzer: catalogItem
        ? decoderBackend === "saleae_native"
          ? createAnalyzerInstanceFromSaleaeCatalog(catalogItem, activeSession.analyzers, startChannel)
          : createAnalyzerInstanceFromSigrokCatalog(catalogItem, activeSession.analyzers, startChannel)
        : createAnalyzerInstance(name, activeSession.analyzers, startChannel, decoderBackend),
      isNew: true,
      sessionId: activeSession.id,
      workbenchSnapshot: activeSession.workbenchSnapshot,
    });
  }

  function beginEditAnalyzer(analyzerId: string) {
    if (editDisabledReason || !activeSession) return;
    const analyzer = activeSession.analyzers.find((item) => item.id === analyzerId);
    if (!analyzer) return;
    setAnalyzerInEdit({ analyzer: { ...analyzer }, isNew: false, sessionId: activeSession.id, workbenchSnapshot: activeSession.workbenchSnapshot });
  }

  async function saveAnalyzerSettings(analyzer: UiAnalyzerInstance) {
    const editor = analyzerInEdit;
    if (!editor) return;
    const saved = await changeSharedAnalyzerSettings(editor.sessionId, (session) => {
      const digitalChannels = [...session.deviceSettings.digitalChannels];
      const hiddenDigitalChannels = makeHiddenDigitalChannels(session.hiddenDigitalChannels);
      const analyzerChannels = analyzerChannelIndexes(analyzer);
      const highestAnalyzerChannel = analyzerChannels.length > 0 ? Math.max(...analyzerChannels) : -1;
      if (highestAnalyzerChannel >= 0) {
        while (digitalChannels.length <= highestAnalyzerChannel) digitalChannels.push(false);
        analyzerChannels.forEach((channel) => {
          digitalChannels[channel] = true;
          hiddenDigitalChannels[channel] = false;
        });
      }
      const channelCount = Math.max(session.settings.channel_count, highestAnalyzerChannel + 1);
      const enabledChannels = enabledChannelIndexes(digitalChannels, channelCount);
      const nextAnalyzers = editor.isNew
        ? [...session.analyzers, analyzer]
        : session.analyzers.map((item) => (item.id === analyzer.id ? analyzer : item));
      return {
        ...session,
        analyzers: nextAnalyzers,
        channelLabels: channelLabelsForCount(channelCount, session.channelLabels),
        hiddenDigitalChannels,
        deviceSettings: { ...session.deviceSettings, digitalChannels },
        settings: {
          ...session.settings,
          channel_count: channelCount,
          enabled_channels: enabledChannels,
        },
        message: `${analyzer.name} settings saved`,
      };
    }, editor.workbenchSnapshot);
    if (!saved) return;
    setAnalyzerInEdit(null);
    window.setTimeout(() => void handleDecodeAnalyzer(editor.sessionId, analyzer.id), 0);
  }

  function selectAnalyzerFrame(sessionId: string, analyzerId: string, frameId: number) {
    updateSession(sessionId, (session) => highlightAnalyzerFrameInSession(session, analyzerId, frameId));
  }

  function goToAnalyzerFrame(
    analyzerId: string,
    frameId: number,
    zoom: boolean,
    providedFrame?: DecodedFrame | AnalyzerFrameRef,
  ) {
    const session = sessionsRef.current.find((item) => item.id === activeSessionIdRef.current);
    const analyzer = session?.analyzers.find((item) => item.id === analyzerId);
    const frame =
      providedFrame ??
      (analyzer ? findAnalyzerFrameById(analyzer.decodedFrames, frameId) : null) ??
      (analyzer ? findAnalyzerRenderedTrackFrameById(analyzer, frameId) : null) ??
      null;
    if (!session || !frame) return;
    selectAnalyzerFrame(session.id, analyzerId, frameId);
    const frameSamples = Math.max(1, frame.end_sample - frame.start_sample);
    // Keep the authoritative span. The React session store is frozen while the
    // frame loop owns the viewport, so a keep-zoom jump that read
    // `session.viewportSamples` would preserve a stale width even once the
    // jump itself lands.
    const currentSamples = readFrameState(session.id)?.view.samples ?? session.viewportSamples;
    if (zoom) {
      const padding = frameSamples * 0.05;
      stepViewport(
        session.id,
        {
          duration_ms: zoomAnimationDurationMs(),
          kind: "animate_to",
          samples: frameSamples + padding * 2,
          start_sample: frame.start_sample - padding,
        },
        frame.start_sample - padding,
        frameSamples + padding * 2,
      );
    } else {
      const center = frame.start_sample + frameSamples / 2;
      stepViewport(
        session.id,
        {
          duration_ms: zoomAnimationDurationMs(),
          kind: "animate_to",
          samples: currentSamples,
          start_sample: center - currentSamples / 2,
        },
        center - currentSamples / 2,
        currentSamples,
      );
    }
  }

  function zoomAnalyzerBubble(analyzerId: string, startSample: number, endSample: number, frameId: number) {
    const session = sessionsRef.current.find((item) => item.id === activeSessionIdRef.current);
    if (!session) return;
    selectAnalyzerFrame(session.id, analyzerId, frameId);
    const span = Math.max(1, endSample - startSample);
    const padding = span * 0.05;
    stepViewport(
      session.id,
      {
        duration_ms: zoomAnimationDurationMs(),
        kind: "animate_to",
        samples: span + padding * 2,
        start_sample: startSample - padding,
      },
      startSample - padding,
      span + padding * 2,
    );
  }

  function openAnalyzerTableFrame(analyzerId: string, frameId: number) {
    if (!activeSession) return;
    setSelectedPanel("analyzers");
    updateSession(activeSession.id, (session) => {
      const highlighted = highlightAnalyzerFrameInSession(session, analyzerId, frameId);
      return highlighted.analyzerDataPane === "table"
        ? highlighted
        : { ...highlighted, analyzerDataPane: "table" };
    });
  }

  function openSidebarPanel(panel: SidebarPanel) {
    const allowed = getSidebarPanelAllowed(panel, activeSession, { showAdvanced: preferences.showAdvancedPanel, remote: Boolean(remote) });
    if (!allowed.isVisible || !allowed.isSelectable) {
      if (activeSession && allowed.disabledReasonKey) {
        updateSession(activeSession.id, (session) => ({
          ...session,
          message: panelsT(allowed.disabledReasonKey as string) ?? session.message,
        }));
      }
      return;
    }
    setSelectedPanel(panel);
  }

  function toggleSidebarPanel(panel: SidebarPanel | undefined) {
    if (!panel) {
      setSelectedPanel(undefined);
      return;
    }
    if (selectedPanel === panel) {
      setSelectedPanel(undefined);
      return;
    }
    openSidebarPanel(panel);
  }

  function invokeCommand(command: UiCommand, payload?: CommandPayload) {
    if (command === SidebarCommands.CloseSidebar) {
      setSelectedPanel(undefined);
      return;
    }

    const sidebarPanel = SIDEBAR_COMMAND_TO_PANEL[command];
    if (sidebarPanel) {
      openSidebarPanel(sidebarPanel);
      return;
    }

    if (command === AnalyzerCommands.AddAnalyzer) {
      // The toolbar sends a stable key: resolving it restores the original
      // choice (HLA entry point included) instead of rebuilding a guess from
      // the catalog id and display name.
      const chosen = analyzerChoiceForCommandKey(availableAnalyzers, payload?.analyzerKey);
      if (chosen) {
        handleAddAnalyzer(chosen);
        return;
      }
      const catalogItem = payload?.analyzerCatalogId
        ? (payload.analyzerBackend === "saleae_native" ? saleaeCatalog : sigrokCatalog)?.decoders.find(
            (item) => item.id === payload.analyzerCatalogId,
          )
        : undefined;
      handleAddAnalyzer(
        catalogItem
          ? {
              backend: payload?.analyzerBackend ?? "sigrok_native",
              catalogItem,
              description: [sigrokCatalogDetailName(catalogItem), catalogItem.desc?.trim()]
                .filter((part, index, parts) => part && parts.indexOf(part) === index)
                .join(" - ") || null,
              name: sigrokCatalogDisplayName(catalogItem),
              runnerStatus: catalogItem.runner_status,
              source:
                payload?.analyzerBackend === "saleae_native"
                  ? "Saleae Native"
                  : catalogItem.kind === "python"
                    ? "Sigrok Python Decoders"
                    : "Sigrok C Decoders",
            }
          : payload?.analyzerName ?? "Async Serial",
        payload?.analyzerBackend ?? "sigrok_native",
      );
      return;
    }

    if (command === MeasurementCommands.AddRange) {
      handleAddRangeMeasurement();
      return;
    }

    if (command === MarkerCommands.AddPair) {
      handleAddMarkerPair();
      return;
    }

    if (command === MarkerCommands.AddMarker) {
      handleAddSingleMarker();
    }
  }

  function handleAddAnalyzer(
    choiceOrName: AnalyzerLibraryChoice | string,
    backend: DecoderBackendKind = "sigrok_native",
  ) {
    if (editDisabledReason || (typeof choiceOrName !== "string" && choiceOrName.disabledReason)) return;
    if (typeof choiceOrName === "string") {
      beginAddAnalyzer(choiceOrName, undefined, backend);
      return;
    }
    if (choiceOrName.hla && activeSession) {
      setAnalyzerInEdit({ analyzer: {
        ...createAnalyzerInstance(choiceOrName.name, activeSession.analyzers, 0, "saleae_native"),
        hla: { ...choiceOrName.hla, upstreamId: "", settings: {} },
      }, isNew: true, sessionId: activeSession.id, workbenchSnapshot: activeSession.workbenchSnapshot });
      return;
    }
    beginAddAnalyzer(choiceOrName.name, undefined, choiceOrName.backend, choiceOrName.catalogItem);
  }

  function handleAddRangeMeasurement() {
    openSidebarPanel("measurements");
    if (!activeSession) return;
    if (activeSession.rangePlacement) return;
    if (!activeSession.summary) {
      updateSession(activeSession.id, (session) => ({
        ...session,
        message: statusT("captureBeforeRange"),
      }));
      return;
    }
    if (activeSession.busy) {
      updateSession(activeSession.id, (session) => ({
        ...session,
        message: statusT("rangeDisabledWhileRecording"),
      }));
      return;
    }
    updateSession(activeSession.id, (session) => ({
      ...session,
      rangePlacement: {
        channelIndex: null,
        currentSample: null,
        startedBy: "command",
        startSample: null,
      },
      message: statusT("rangePlacementHint"),
    }));
  }

  function handleAddMarkerPair() {
    if (editDisabledReason) return;
    openSidebarPanel("timingMarkers");
    if (!activeSession) return;
    if (!activeSession.summary) {
      updateSession(activeSession.id, (session) => ({
        ...session,
        message: statusT("captureBeforeMarkerPair"),
      }));
      return;
    }
    if (activeSession.busy) {
      updateSession(activeSession.id, (session) => ({
        ...session,
        message: statusT("markersDisabledWhileRecording"),
      }));
      return;
    }
    if (activeSession.timingMarkerPlacement) return;
    updateSession(activeSession.id, (session) => ({
      ...session,
      timingMarkerPlacement: createTimingMarkerPlacement(
        session,
        "pair",
        initialTimingMarkerSample(session),
      ),
      timingMarkers: session.timingMarkers.map((marker) => ({ ...marker, selected: false })),
      message: statusT("markerPairPlacementHint"),
    }));
  }

  function handleAddSingleMarker() {
    if (editDisabledReason) return;
    openSidebarPanel("timingMarkers");
    if (!activeSession) return;
    if (!activeSession.summary) {
      updateSession(activeSession.id, (session) => ({
        ...session,
        message: statusT("captureBeforeSingleMarker"),
      }));
      return;
    }
    if (activeSession.busy) {
      updateSession(activeSession.id, (session) => ({
        ...session,
        message: statusT("markersDisabledWhileRecording"),
      }));
      return;
    }
    if (activeSession.timingMarkerPlacement) return;
    updateSession(activeSession.id, (session) => ({
      ...session,
      timingMarkerPlacement: createTimingMarkerPlacement(
        session,
        "single",
        initialTimingMarkerSample(session),
      ),
      timingMarkers: session.timingMarkers.map((marker) => ({ ...marker, selected: false })),
      message: statusT("singleMarkerPlacementHint"),
    }));
  }

  function initialTimingMarkerSample(session: UiSession) {
    const pointerX = lastPointerXRef.current;
    const stage = document.querySelector<HTMLElement>(".timingMarkerStage");
    if (pointerX == null || !stage) return undefined;
    const rect = stage.getBoundingClientRect();
    if (pointerX < rect.left || pointerX > rect.right) return undefined;
    const ratio = (pointerX - rect.left) / Math.max(1, rect.width);
    // Map through the authoritative view: the session store is frozen while the
    // frame loop owns the viewport, which would place a marker at the wrong sample.
    const liveView = readFrameState(session.id)?.view;
    const viewStart = liveView?.start_sample ?? session.viewportStart;
    const viewSamples = liveView?.samples ?? session.viewportSamples;
    const total = session.summary?.metadata.sample_count ?? viewSamples;
    return clampSamplePoint(viewStart + ratio * viewSamples, total);
  }

  function addSingleMarkerAtSample(sample: number) {
    if (editDisabledReason || !activeSession?.summary || activeSession.busy || activeSession.timingMarkerPlacement) return;
    const marker = createTimingMarker(activeSession, "single", sample);
    void changeTimingMarkers(activeSession.id, (markers) => [...markers.map((m) => ({ ...m, graphPopupOpen: null, selected: false })), marker]);
  }

  function closeSession(sessionId: string) {
    const target = sessions.find((session) => session.id === sessionId);
    if (!target || target.busy) return;
    const nextSessions = sessions.filter((session) => session.id !== sessionId);
    const targetIndex = sessions.findIndex((session) => session.id === sessionId);
    if (remoteRuntimeForSession(sessionId)) dismissedRemoteSessions.current.add(sessionId);
    void releaseGraphSession(sessionId).catch((error) => setStartupMessage(String(error)));
    mcpCaptureSessionsRef.current.delete(sessionId);
    setSessions(nextSessions);
    if (activeSessionId === sessionId) {
      const nextActive = nextSessions[Math.min(targetIndex, nextSessions.length - 1)] ?? null;
      setActiveSessionId(nextActive?.id ?? null);
      if (!nextActive) {
        setSelectedPanel((panel) => (panel === "extensions" ? panel : undefined));
      }
    }
  }

  function createSessionFromFooter(deviceId = selectedDevice) {
    setFooterPopover(null);
    createSession(deviceId);
  }

  function createSessionFromStartScreen(deviceId: string) {
    setDraftSelectedDevice(deviceId);
    createSession(deviceId);
    if (isWebUsbRuntime()) setSelectedPanel("devices");
  }

  function duplicateSessionSetup(sessionId: string) {
    const source = sessions.find((session) => session.id === sessionId);
    if (!source || source.busy) return;
    setFooterPopover(null);
    createSession(source.selectedDevice, source);
  }

  useEffect(() => {
    if (!selectedPanel) return;
    const allowed = getSidebarPanelAllowed(selectedPanel, activeSession, {
      showAdvanced: preferences.showAdvancedPanel,
      remote: Boolean(remote),
    });
    if (!allowed.isVisible || !allowed.isSelectable) {
      setSelectedPanel(undefined);
    }
    // showAdvancedPanel matters here: hiding the advanced panel must close it if
    // it is the panel currently open.
  }, [activeSession, preferences.showAdvancedPanel, remote, selectedPanel]);

  useEffect(() => {
    const shortcutState = sidebarShortcutRef.current;
    function clearShortcutSequence() {
      shortcutState.prefix = null;
      if (shortcutState.timeout !== null) {
        window.clearTimeout(shortcutState.timeout);
        shortcutState.timeout = null;
      }
    }

    function isEditableTarget(target: EventTarget | null) {
      if (!(target instanceof HTMLElement)) return false;
      if (target.closest("[data-terminal-root]")) return true;
      const tagName = target.tagName.toLowerCase();
      return tagName === "input" || tagName === "textarea" || tagName === "select" || target.isContentEditable;
    }

    function handleKeyDown(event: KeyboardEvent) {
      if (isEditableTarget(event.target)) return;

      const key = event.key.toLowerCase();
      const hasCommandModifier = event.metaKey || event.ctrlKey;
      const hasSelectedTimingMarker = Boolean(activeSession?.timingMarkers.some((marker) => marker.selected));

      if (hasCommandModifier && !event.altKey && !event.shiftKey && key === "z" && activeSession?.workbenchSnapshot?.undo_batch_id && !activeSession.busy) {
        event.preventDefault();
        void undoAnnotations(activeSession.id);
        return;
      }

      if (key === "escape" && activeSession?.timingMarkerPlacement) {
        event.preventDefault();
        updateSession(activeSession.id, (session) => ({
          ...session,
          timingMarkerPlacement: null,
          message: statusT("markerPlacementCanceled"),
        }));
        return;
      }

      if (key === "escape" && hasSelectedTimingMarker && activeSession) {
        event.preventDefault();
        updateSession(activeSession.id, (session) => ({
          ...session,
          timingMarkers: session.timingMarkers.map((marker) => ({
            ...marker,
            graphPopupOpen: null,
            selected: false,
          })),
        }));
        return;
      }

      if (!hasCommandModifier && !event.altKey && (key === "backspace" || key === "delete") && hasSelectedTimingMarker && activeSession) {
        event.preventDefault();
        void changeTimingMarkers(activeSession.id, (markers) => markers.filter((m) => !m.selected || m.isCaptureTrigger));
        return;
      }

      if (hasCommandModifier && !event.altKey && key === "a" && hasSelectedTimingMarker && activeSession) {
        event.preventDefault();
        updateSession(activeSession.id, (session) => ({
          ...session,
          timingMarkers: session.timingMarkers.map((marker) => ({ ...marker, selected: true })),
        }));
        return;
      }

      if (hasCommandModifier && !event.altKey && key === "g") {
        event.preventDefault();
        clearShortcutSequence();
        invokeCommand(MeasurementCommands.AddRange);
        return;
      }

      if (hasCommandModifier && !event.altKey && key === "t") {
        event.preventDefault();
        clearShortcutSequence();
        invokeCommand(event.shiftKey ? MarkerCommands.AddMarker : MarkerCommands.AddPair);
        return;
      }

      if (key === "shift" && activeSession?.summary && !activeSession.rangePlacement && !event.repeat) {
        updateSession(activeSession.id, (session) => ({
          ...session,
          rangePlacement: {
            channelIndex: null,
            currentSample: null,
            startedBy: "selectionKey",
            startSample: null,
          },
          message: statusT("rangePlacementHint"),
        }));
        return;
      }

      if (event.metaKey || event.ctrlKey || event.altKey) return;

      if (shortcutState.prefix) {
        const prefix = shortcutState.prefix;
        clearShortcutSequence();
        if (prefix === "m" && key === "d" && hasSelectedTimingMarker && activeSession) {
          event.preventDefault();
          void changeTimingMarkers(activeSession.id, (markers) => markers.filter((m) => !m.selected || m.isCaptureTrigger));
          return;
        }
        const command = prefix === "n" ? SIDEBAR_SHORTCUT_TO_COMMAND[key] : undefined;
        if (command) {
          event.preventDefault();
          invokeCommand(command);
        }
        return;
      }

      if (activeSession?.summary) {
        const viewportCenter = activeSession.viewportStart + activeSession.viewportSamples / 2;
        const viewportAnchor = activeSession.viewportStart + activeSession.viewportSamples * graphPointerRatioRef.current;
        if (key === "arrowup" || key === "=" || key === "w") {
          event.preventDefault();
          event.stopImmediatePropagation();
          const samples = activeSession.viewportSamples * 0.5;
          stepViewport(
            activeSession.id,
            {
              anchor_ratio: graphPointerRatioRef.current,
              duration_ms: zoomAnimationDurationMs(),
              factor: 0.5,
              kind: "zoom",
            },
            viewportAnchor - samples * graphPointerRatioRef.current,
            samples,
          );
          return;
        }
        if (key === "arrowdown" || key === "-" || key === "s") {
          event.preventDefault();
          event.stopImmediatePropagation();
          const samples = activeSession.viewportSamples * 2;
          stepViewport(
            activeSession.id,
            {
              anchor_ratio: graphPointerRatioRef.current,
              duration_ms: zoomAnimationDurationMs(),
              factor: 2,
              kind: "zoom",
            },
            viewportAnchor - samples * graphPointerRatioRef.current,
            samples,
          );
          return;
        }
        if (key === "arrowleft" || key === "a") {
          event.preventDefault();
          event.stopImmediatePropagation();
          stepViewport(
            activeSession.id,
            {
              delta_samples: -activeSession.viewportSamples / 3,
              duration_ms: zoomAnimationDurationMs(),
              kind: "pan_samples",
            },
            activeSession.viewportStart - activeSession.viewportSamples / 3,
            activeSession.viewportSamples,
          );
          return;
        }
        if (key === "arrowright" || key === "d") {
          event.preventDefault();
          event.stopImmediatePropagation();
          stepViewport(
            activeSession.id,
            {
              delta_samples: activeSession.viewportSamples / 3,
              duration_ms: zoomAnimationDurationMs(),
              kind: "pan_samples",
            },
            activeSession.viewportStart + activeSession.viewportSamples / 3,
            activeSession.viewportSamples,
          );
          return;
        }
      }

      if (key === "c" && getSidebarPanelAllowed("cursors", activeSession).isSelectable && activeSession) {
        event.preventDefault();
        updateSession(activeSession.id, (session) => ({
          ...session,
          cursorState: { ...session.cursorState, visible: !session.cursorState.visible },
        }));
        return;
      }

      if (key === "n") {
        event.preventDefault();
        shortcutState.prefix = "n";
        shortcutState.timeout = window.setTimeout(clearShortcutSequence, 900);
        return;
      }

      if (key === "m" && hasSelectedTimingMarker) {
        event.preventDefault();
        shortcutState.prefix = "m";
        shortcutState.timeout = window.setTimeout(clearShortcutSequence, 900);
      }
    }

    function handleKeyUp(event: KeyboardEvent) {
      if (isEditableTarget(event.target)) return;
      if (event.key.toLowerCase() !== "shift") return;
      if (activeSession?.rangePlacement?.startedBy !== "selectionKey") return;
      if (activeSession.rangePlacement.startSample !== null) return;
      updateSession(activeSession.id, (session) => ({
        ...session,
        rangePlacement: null,
        message: t("rangePlacementCanceled"),
      }));
    }

    document.addEventListener("keydown", handleKeyDown);
    document.addEventListener("keyup", handleKeyUp);
    return () => {
      clearShortcutSequence();
      document.removeEventListener("keydown", handleKeyDown);
      document.removeEventListener("keyup", handleKeyUp);
    };
  });

  // The footer reports the horizontal range — the time the viewport spans — rather
  // than samples per pixel. "S/px" describes the renderer's sampling, which is not
  // something the user reasons about; the span is, and it is the number Logic 2
  // shows in this corner. Read the span from the authoritative frame view, since
  // the session store is frozen while the frame loop owns the viewport.
  const footerSamples =
    (activeSession ? readFrameState(activeSession.id)?.view.samples : undefined) ??
    activeSession?.viewportSamples ??
    0;
  const zoomLabel =
    activeSession?.summary && footerSamples > 0
      ? formatSeconds(footerSamples / Math.max(1, activeSession.summary.metadata.sample_rate_hz))
      : "Zoom";
  const analyzerEditSession = analyzerInEdit
    ? sessions.find((session) => session.id === analyzerInEdit.sessionId) ?? null
    : null;

  const saveSession = sessions.find((session) => session.id === saveSessionId);

  const connectedDesktopHostSummaries = useMemo(
    () =>
      desktopRemotes.map((host) => ({
        hostId: host.hostId,
        origin: host.origin,
        hostLabel: host.hostLabel,
        online: host.online,
        devices: host.devices,
        deviceCount: host.devices.length,
        sessionCount: sessions.filter((s) => parseRemoteSessionKey(s.id)?.hostId === host.hostId).length,
      })),
    [desktopRemotes, sessions],
  );

  const remoteClients = activeRemote ? activeRemote.clients() : [];
  const remoteHardwareBusy = activeRemote ? activeRemote.hardwareBusy() : [];
  const canControlRemote = Boolean(activeRemote && (activeRemote.connection.can_edit || activeRemote.connection.can_capture));
  const activeSessionControlsMe = Boolean(activeRemote && activeSession && activeRemote.controls(activeSession.id));
  const activeSessionController = activeRemote && activeSession ? activeRemote.controllerOf(activeSession.id) : null;
  const activeSessionPendingRequest = activeRemote && activeSession ? activeRemote.pendingRequestOf(activeSession.id) : null;
  const activeSessionHasScratchpad = Boolean(
    activeRemote && activeSession && !activeSessionControlsMe && localScratchpadSessionsRef.current.has(activeSession.id),
  );
  const incomingControlRequest = (() => {
    if (activeRemote && activeSession && activeSessionControlsMe && activeSessionPendingRequest) {
      return { sessionId: activeSession.id, sessionName: activeSession.name, request: activeSessionPendingRequest };
    }
    for (const s of sessions) {
      const sessionRemote = remoteRuntimeForSession(s.id);
      if (sessionRemote?.controls(s.id)) {
        const req = sessionRemote.pendingRequestOf(s.id);
        if (req) return { sessionId: s.id, sessionName: s.name, request: req };
      }
    }
    return null;
  })();
  // Keep collabVersion referenced so React re-evaluates remote snapshots.
  void collabVersion;

  async function handleClaimControl(sessionId: string) {
    const targetRemote = remoteRuntimeForSession(sessionId);
    if (!targetRemote || collabBusy) return;
    setCollabBusy(true);
    try {
      await targetRemote.claimControl(sessionId);
      controlledSessionsRef.current.add(sessionId);
      localScratchpadSessionsRef.current.delete(sessionId);
      failedPresentationEdits.current.delete(sessionId);
      setCollabNotice(i18n.t("remote:collabControlGranted"));
      setCollabVersion((v) => v + 1);
      await refreshWorkbench(sessionId, true);
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  async function handleRequestControl(sessionId: string) {
    const targetRemote = remoteRuntimeForSession(sessionId);
    if (!targetRemote || collabBusy) return;
    setCollabBusy(true);
    try {
      const result = await targetRemote.requestControl(sessionId);
      setCollabVersion((v) => v + 1);
      if (result.granted) {
        controlledSessionsRef.current.add(sessionId);
        localScratchpadSessionsRef.current.delete(sessionId);
        failedPresentationEdits.current.delete(sessionId);
        setCollabNotice(i18n.t("remote:collabControlGranted"));
        await refreshWorkbench(sessionId, true);
      }
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  async function handleRespondControl(sessionId: string, approve: boolean, requesterId?: string) {
    const targetRemote = remoteRuntimeForSession(sessionId);
    if (!targetRemote || collabBusy) return;
    setCollabBusy(true);
    try {
      await targetRemote.respondControlRequest(sessionId, approve, requesterId);
      if (approve) controlledSessionsRef.current.delete(sessionId);
      setCollabVersion((v) => v + 1);
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  async function handleTransferControl(sessionId: string, targetClientId: string) {
    const targetRemote = remoteRuntimeForSession(sessionId);
    if (!targetRemote || collabBusy) return;
    setCollabBusy(true);
    try {
      await targetRemote.transferControl(sessionId, targetClientId);
      controlledSessionsRef.current.delete(sessionId);
      setCollabVersion((v) => v + 1);
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  async function handleReleaseControl(sessionId: string) {
    const targetRemote = remoteRuntimeForSession(sessionId);
    if (!targetRemote || collabBusy) return;
    setCollabBusy(true);
    try {
      await targetRemote.releaseControl(sessionId);
      controlledSessionsRef.current.delete(sessionId);
      setCollabVersion((v) => v + 1);
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  async function handleSyncSharedView(sessionId: string) {
    const targetRemote = remoteRuntimeForSession(sessionId);
    if (!targetRemote || collabBusy) return;
    setCollabBusy(true);
    try {
      localScratchpadSessionsRef.current.delete(sessionId);
      setCollabVersion((v) => v + 1);
      await refreshWorkbench(sessionId, true);
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  async function handleRenameClient() {
    if (!activeRemote || collabBusy) return;
    const trimmed = clientNameDraft.trim();
    if (!trimmed) return;
    setCollabBusy(true);
    try {
      await activeRemote.renameClient(trimmed);
      setEditingClientName(false);
      setCollabVersion((v) => v + 1);
    } catch (error) {
      setCollabNotice(String(error));
    } finally {
      setCollabBusy(false);
    }
  }

  const collabPillTone = !canControlRemote
    ? "neutral"
    : activeSessionControlsMe
      ? "controlling"
      : activeSessionController
        ? "local"
        : "unclaimed";
  const collabPillLabel = !canControlRemote
    ? i18n.t("remote:collabViewOnly")
    : activeSessionControlsMe
      ? i18n.t("remote:collabControlling")
      : activeSessionController
        ? i18n.t("remote:collabLocalOnly", { name: activeSessionController.name })
        : i18n.t("remote:collabUnclaimed");
  const onlineBrowserCount = Math.max(1, remoteClients.filter((c) => c.online !== false).length);

  return (
    <main className="logic-root"
      onDragOver={remote ? (event) => {
        if (event.dataTransfer.types.includes("Files")) event.preventDefault();
      } : undefined}
      onDrop={remote ? (event) => {
        const file = event.dataTransfer.files[0];
        if (!file) return;
        event.preventDefault();
        void importBrowserCapture(file);
      } : undefined}>
      <section className="appContent">
        <WorkbenchWindowBar
          badge={remote?.hostLabel ? `REMOTE · ${remote.hostLabel}` : undefined}
          status={<span>{activeRemote && !activeRemoteOnline ? i18n.t("remote:offline") : activeMessage}</span>}
        >
          {!isWebUsbRuntime() && <button className="tool-button text-tool" disabled={Boolean(remote)} title={i18n.t(remote ? "remote:hostOnlyControl" : "terminal:open")} onClick={() => window.dispatchEvent(new Event("sigpilot:toggle-terminal"))}>
            <Terminal size={14} />
            {i18n.t("terminal:title")}
          </button>}
          {!isWebUsbRuntime() && <button className="tool-button text-tool" disabled={Boolean(remote && editDisabledReason)} title={(remote && editDisabledReason) || t("openCapture")} onClick={handleOpen}>
            <FolderOpen size={14} />
            {t("open")}
          </button>}
          {activeRemote && (
            <div className="windowBarMenuAnchor" ref={collabMenuRef}>
              <button
                className={`tool-button text-tool remoteCollabPill ${collabPillTone} ${collabMenuOpen ? "active" : ""}`}
                type="button"
                aria-expanded={collabMenuOpen}
                aria-haspopup="menu"
                data-testid="remote-collab-trigger"
                onClick={() => setCollabMenuOpen((open) => !open)}
              >
                <span className={`remoteCollabDot ${collabPillTone}`} />
                {!remote && activeRemoteEntry?.hostLabel && (
                  <span className="remoteCollabHostTag">
                    <Globe size={11} />
                    {activeRemoteEntry.hostLabel}
                  </span>
                )}
                <span className="remoteCollabPillText">{collabPillLabel}</span>
                <span className="remoteCollabCount">
                  <Users size={11} />
                  {onlineBrowserCount}
                </span>
                {incomingControlRequest && <span className="remoteCollabAlertDot" />}
                <ChevronDown size={12} />
              </button>
              {collabMenuOpen && (
                <div className="windowBarDropdownMenu remoteCollabMenu" role="menu" data-testid="remote-collab-popover">
                  {!remote && activeRemoteEntry?.hostLabel && (
                    <>
                      <div className="remoteCollabHostBanner">
                        <Globe size={12} />
                        <span>{activeRemoteEntry.hostLabel}</span>
                      </div>
                      <div className="windowBarMenuDivider" role="separator" />
                    </>
                  )}
                  <div className="windowBarMenuSectionLabel">{i18n.t("remote:collabYourIdentity")}</div>
                  <div className="remoteCollabIdentityRow">
                    {editingClientName ? (
                      <form
                        className="remoteCollabRenameForm"
                        onSubmit={(event) => {
                          event.preventDefault();
                          void handleRenameClient();
                        }}
                      >
                        <input
                          value={clientNameDraft}
                          maxLength={80}
                          autoFocus
                          onChange={(event) => setClientNameDraft(event.target.value)}
                        />
                        <button type="submit" disabled={collabBusy || !clientNameDraft.trim()}>
                          {i18n.t("remote:collabRenameSave")}
                        </button>
                      </form>
                    ) : (
                      <>
                        <span className="remoteCollabName">{activeRemote.connection.client.name}</span>
                        <button
                          type="button"
                          className="remoteCollabInlineBtn"
                          onClick={() => {
                            setClientNameDraft(activeRemote.connection.client.name);
                            setEditingClientName(true);
                          }}
                        >
                          <Pencil size={11} />
                          {i18n.t("remote:collabRename")}
                        </button>
                      </>
                    )}
                  </div>

                  {activeSession && canControlRemote && (
                    <>
                      <div className="windowBarMenuDivider" role="separator" />
                      <div className="windowBarMenuSectionLabel">{i18n.t("remote:collabSessionControl")}</div>
                      <p className="remoteCollabHint">
                        {activeSessionControlsMe
                          ? i18n.t("remote:collabYouControl")
                          : activeSessionController
                            ? i18n.t("remote:collabControlledBy", { name: activeSessionController.name })
                            : i18n.t("remote:collabNoController")}
                      </p>
                      {activeSessionControlsMe ? (
                        <>
                          {activeSessionPendingRequest && (
                            <div className="remoteCollabRequestBox">
                              <span>
                                {i18n.t("remote:collabIncomingRequest", { name: activeSessionPendingRequest.requester_name })}
                              </span>
                              <div className="remoteCollabRequestActions">
                                <button
                                  type="button"
                                  className="remoteCollabApproveBtn"
                                  disabled={collabBusy}
                                  onClick={() => void handleRespondControl(activeSession.id, true, activeSessionPendingRequest.requester_id)}
                                >
                                  {i18n.t("remote:collabApprove")}
                                </button>
                                <button
                                  type="button"
                                  disabled={collabBusy}
                                  onClick={() => void handleRespondControl(activeSession.id, false, activeSessionPendingRequest.requester_id)}
                                >
                                  {i18n.t("remote:collabDeny")}
                                </button>
                              </div>
                            </div>
                          )}
                          {remoteClients.filter((c) => c.id !== activeRemote.connection.client.id && c.online !== false).length > 0 && (
                            <>
                              <div className="windowBarMenuSectionLabel">{i18n.t("remote:collabTransferTo")}</div>
                              {remoteClients
                                .filter((c) => c.id !== activeRemote.connection.client.id && c.online !== false)
                                .map((peer) => (
                                  <button
                                    key={peer.id}
                                    className="windowBarMenuItem"
                                    type="button"
                                    disabled={collabBusy}
                                    onClick={() => void handleTransferControl(activeSession.id, peer.id)}
                                  >
                                    <span>{peer.name}</span>
                                    <ArrowRightLeft size={12} />
                                  </button>
                                ))}
                            </>
                          )}
                          <button
                            className="windowBarMenuItem"
                            type="button"
                            disabled={collabBusy}
                            onClick={() => void handleReleaseControl(activeSession.id)}
                          >
                            <span>{i18n.t("remote:collabReleaseControl")}</span>
                          </button>
                        </>
                      ) : activeSessionController ? (
                        <>
                          {activeSessionPendingRequest?.requester_id === activeRemote.connection.client.id ? (
                            <p className="remoteCollabPendingNote">
                              {i18n.t("remote:collabRequestPending", { name: activeSessionController.name })}
                            </p>
                          ) : (
                            <button
                              className="windowBarMenuItem remoteCollabPrimaryItem"
                              type="button"
                              disabled={collabBusy}
                              onClick={() => void handleRequestControl(activeSession.id)}
                            >
                              <span>{i18n.t("remote:collabRequestControl")}</span>
                            </button>
                          )}
                          {activeSessionHasScratchpad && (
                            <button
                              className="windowBarMenuItem"
                              type="button"
                              disabled={collabBusy}
                              onClick={() => void handleSyncSharedView(activeSession.id)}
                            >
                              <span>{i18n.t("remote:collabSyncShared")}</span>
                            </button>
                          )}
                        </>
                      ) : (
                        <button
                          className="windowBarMenuItem remoteCollabPrimaryItem"
                          type="button"
                          disabled={collabBusy}
                          onClick={() => void handleClaimControl(activeSession.id)}
                        >
                          <span>{i18n.t("remote:collabClaimControl")}</span>
                        </button>
                      )}
                    </>
                  )}

                  {remoteHardwareBusy.length > 0 && (
                    <>
                      <div className="windowBarMenuDivider" role="separator" />
                      <div className="windowBarMenuSectionLabel">{i18n.t("remote:collabHardwareStatus")}</div>
                      {remoteHardwareBusy.map((lock) => (
                        <div className="remoteCollabHardwareRow" key={lock.job_id}>
                          <code>{activeRemote.toWireDeviceId(lock.device_id) || "default"}</code>
                          <span>{lock.client_name}</span>
                        </div>
                      ))}
                    </>
                  )}

                  <div className="windowBarMenuDivider" role="separator" />
                  <div className="windowBarMenuSectionLabel">
                    {i18n.t("remote:collabOnlineBrowsers")} ({remoteClients.length})
                  </div>
                  <div className="remoteCollabClientList">
                    {remoteClients.map((peer) => {
                      const isMe = peer.id === activeRemote.connection.client.id;
                      const isController = activeSessionController?.id === peer.id;
                      return (
                        <div className="remoteCollabClientRow" key={peer.id}>
                          <span className={`remotePresenceDot ${peer.online === false ? "offline" : "online"}`} />
                          <span className="remoteCollabClientName">{peer.name}</span>
                          {isMe && <span className="remoteCollabTag">{i18n.t("remote:collabYouBadge")}</span>}
                          {isController && <span className="remoteCollabTag controller">{i18n.t("remote:collabControllerBadge")}</span>}
                          {peer.online === false && <span className="remoteCollabTag offline">{i18n.t("remote:collabOfflineBadge")}</span>}
                        </div>
                      );
                    })}
                  </div>
                  {!remote && activeRemoteEntry?.hostId && (
                    <>
                      <div className="windowBarMenuDivider" role="separator" />
                      <button
                        className="windowBarMenuItem"
                        type="button"
                        onClick={() => {
                          setCollabMenuOpen(false);
                          if (activeRemoteEntry.hostId) handleDisconnectDesktopRemote(activeRemoteEntry.hostId);
                        }}
                      >
                        <Unplug size={12} />
                        <span>{i18n.t("remote:clientDisconnect")}</span>
                      </button>
                    </>
                  )}
                </div>
              )}
            </div>
          )}
          {remote && <button className="tool-button text-tool" type="button" onClick={onRemoteLogout} title={i18n.t("remote:logout")}>
            <LogOut size={14} />
            {i18n.t("remote:logout")}
          </button>}
          <button
            className="tool-button text-tool"
            title={t("saveCapture")}
            onClick={handleSave}
            disabled={!activeSession?.summary || activeSession.busy || Boolean(activeRemote && !activeRemoteOnline)}
          >
            <Save size={14} />
            {t("save")}
          </button>
          {!isWebUsbRuntime() && !remote && (
            <div className="windowBarMenuAnchor" ref={exportMenuRef}>
              <button
                className={`tool-button text-tool ${exportMenuOpen ? "active" : ""}`}
                title={t("exportMenuTitle")}
                aria-expanded={exportMenuOpen}
                aria-haspopup="menu"
                data-testid="export-menu-trigger"
                onClick={() => setExportMenuOpen((open) => !open)}
                type="button"
              >
                <FileDown size={14} />
                {t("export")}
                <ChevronDown size={12} />
              </button>
              {exportMenuOpen && (
                <div className="windowBarDropdownMenu" role="menu" data-testid="export-menu-popover">
                  <div className="windowBarMenuSectionLabel">{t("exportSectionCurrent")}</div>
                  <button
                    className="windowBarMenuItem"
                    role="menuitem"
                    type="button"
                    data-testid="export-format-sal"
                    disabled={!activeSession?.summary || activeSession.busy}
                    onClick={() => void handleExportCompatibleFormat("sal")}
                  >
                    <span>{t("exportAsSal")}</span>
                    <code>.sal</code>
                  </button>
                  <button
                    className="windowBarMenuItem"
                    role="menuitem"
                    type="button"
                    data-testid="export-format-sr"
                    disabled={!activeSession?.summary || activeSession.busy}
                    onClick={() => void handleExportCompatibleFormat("sr")}
                  >
                    <span>{t("exportAsSr")}</span>
                    <code>.sr</code>
                  </button>
                  <button
                    className="windowBarMenuItem"
                    role="menuitem"
                    type="button"
                    data-testid="export-format-vcd"
                    disabled={!activeSession?.summary || activeSession.busy}
                    onClick={() => void handleExportCompatibleFormat("vcd")}
                  >
                    <span>{t("exportAsVcd")}</span>
                    <code>.vcd</code>
                  </button>
                  <div className="windowBarMenuDivider" role="separator" />
                  <div className="windowBarMenuSectionLabel">{t("exportSectionTools")}</div>
                  <button
                    className="windowBarMenuItem"
                    role="menuitem"
                    type="button"
                    data-testid="open-format-converter"
                    onClick={() => {
                      setExportMenuOpen(false);
                      setConvertDialogOpen(true);
                    }}
                  >
                    <span className="windowBarMenuItemLead">
                      <ArrowRightLeft size={13} />
                      {t("openFormatConverter")}
                    </span>
                  </button>
                  <button
                    className="windowBarMenuItem subtle"
                    role="menuitem"
                    type="button"
                    data-testid="open-companion-preferences"
                    onClick={() => {
                      setExportMenuOpen(false);
                      setPreferencesOpen(true);
                    }}
                  >
                    <span className="windowBarMenuItemLead">
                      <Settings2 size={13} />
                      {t("companionSettingLabel", {
                        mode:
                          preferences.companionExportFormat === "none"
                            ? t("companionModeOff")
                            : `.${preferences.companionExportFormat}`,
                      })}
                    </span>
                  </button>
                </div>
              )}
            </div>
          )}
        </WorkbenchWindowBar>

        {(activeRemote || desktopRemotes.length > 0) && incomingControlRequest && (
          <div className="remoteCollabBanner" role="status" data-testid="remote-control-request-banner">
            <span>
              {i18n.t("remote:collabIncomingRequest", { name: incomingControlRequest.request.requester_name })}
              {incomingControlRequest.sessionId !== activeSession?.id ? ` (${incomingControlRequest.sessionName})` : ""}
            </span>
            <div className="remoteCollabBannerActions">
              <button
                type="button"
                className="remoteCollabApproveBtn"
                disabled={collabBusy}
                onClick={() =>
                  void handleRespondControl(
                    incomingControlRequest.sessionId,
                    true,
                    incomingControlRequest.request.requester_id,
                  )
                }
              >
                {i18n.t("remote:collabApprove")}
              </button>
              <button
                type="button"
                disabled={collabBusy}
                onClick={() =>
                  void handleRespondControl(
                    incomingControlRequest.sessionId,
                    false,
                    incomingControlRequest.request.requester_id,
                  )
                }
              >
                {i18n.t("remote:collabDeny")}
              </button>
            </div>
          </div>
        )}
        {(activeRemote || desktopRemotes.length > 0) && !incomingControlRequest && collabNotice && (
          <div className="remoteCollabBanner notice" role="status">
            <span>{collabNotice}</span>
            <button type="button" className="remoteCollabDismissBtn" onClick={() => setCollabNotice(null)} aria-label="Dismiss">
              <X size={12} />
            </button>
          </div>
        )}

        <section className={`mainArea ${activeSession ? "" : "emptySession"}`}>
          <section className="graphRowsMain">
            <div className="topArea">
              <div className="channelLabelHeader">
                <span className="channelCounter">
                  {activeSession
                    ? `${visibleChannelIndexes.length + visibleAnalogChannelEntries.length} Channels`
                    : "Select Device"}
                </span>
              </div>
              <div className="aboveGraph">
                <TimingDisplayCanvas
                  graphWidthPx={activeSession?.canvasWidth ?? 0}
                  sampleRateHz={activeSession?.summary?.metadata.sample_rate_hz ?? activeSettings.sample_rate_hz}
                  sessionId={activeSession?.id}
                  themeRevision={themeRevision}
                  timeOriginSample={activeSession?.summary?.metadata.trigger?.sample_index ?? 0}
                  viewportSamples={activeSession?.summary ? activeSession.viewportSamples : 0}
                  viewportStart={activeSession?.summary ? activeSession.viewportStart : 0}
                />
                <LogicToolbar
                  availableAnalyzers={availableAnalyzers}
                  busy={Boolean(activeSession?.busy)}
                  captureDisabledReason={captureDisabledReason}
                  editDisabledReason={editDisabledReason}
                  hasCapture={Boolean(activeSession?.summary)}
                  memoryUsage={activeSession?.memoryUsage ?? null}
                  readOnly={Boolean(activeSession?.readOnly || (activeRemote && (!activeRemote.connection.can_capture || !activeRemoteOnline)))}
                  onCommand={invokeCommand}
                  onFit={fitViewport}
                  onStart={handleCapture}
                  onStop={handleCancel}
                  onZoomIn={() => zoomViewport(0.5)}
                  onZoomOut={() => zoomViewport(2)}
                />
              </div>
            </div>

            {activeSession ? (
              <>
                <div className="graph rowV2" onScroll={handleGraphScroll} ref={graphScrollerRef}>
                  <div
                    className="contentContainer rowV2"
                    style={{ height: graphContentHeight, minHeight: graphContentHeight }}
                  >
                    <div className="labelsBackground" />
                    <DragDropContext
                      onDragEnd={finishChannelReorder}
                      onDragStart={beginChannelReorder}
                    >
                      <StrictModeDroppable droppableId={`channel-labels-${activeSession.id}`}>
                        {(droppableProvided) => (
                          <div
                            className={`channelLabels ${channelReorderActive ? "reorderingActive" : ""}`}
                            ref={droppableProvided.innerRef}
                            {...droppableProvided.droppableProps}
                          >
                            {visibleChannelIndexes.map((channelIndex, rowIndex) => (
                              <Draggable
                                draggableId={`channel-${channelIndex}`}
                                index={rowIndex}
                                key={channelIndex}
                              >
                                {(draggableProvided, draggableSnapshot) => (
                                  <div
                                    className={[
                                      "channelDragItem",
                                      draggableSnapshot.isDragging ? "dragging" : "",
                                      draggableSnapshot.isDropAnimating ? "dropping" : "",
                                    ]
                                      .filter(Boolean)
                                      .join(" ")}
                                    data-channel-index={channelIndex}
                                    ref={draggableProvided.innerRef}
                                    {...draggableProvided.draggableProps}
                                    onMouseDown={() => {
                                      const { activeElement } = document;
                                      if (activeElement instanceof HTMLElement) activeElement.blur();
                                    }}
                                    style={{
                                      ...draggableProvided.draggableProps.style,
                                      height: visibleOuterRowHeights[rowIndex],
                                      zIndex: draggableSnapshot.isDragging ? 5000 : undefined,
                                    }}
                                  >
                                    <div className="channelLabelCell">
                                      <ChannelLabelRow
                                        analyzers={activeSession.analyzers}
                                        dragHandleProps={draggableProvided.dragHandleProps}
                                        index={channelIndex}
                                        isDragging={draggableSnapshot.isDragging}
                                        isEditing={editingChannel === channelIndex}
                                        isEnabled
                                        isTrigger={activeSession.deviceSettings.triggerChannel === channelIndex}
                                        label={visibleChannelLabels[rowIndex]}
                                        onContextMenu={(event) => {
                                          event.preventDefault();
                                          setEditingChannel(null);
                                          setChannelContextMenu({
                                            channelIndex,
                                            source: "label",
                                            x: event.clientX,
                                            y: event.clientY,
                                          });
                                        }}
                                        onEditEnd={() => setEditingChannel(null)}
                                        onEditStart={() => {
                                          setChannelContextMenu(null);
                                          setEditingChannel(channelIndex);
                                        }}
                                        onRename={(name) => renameChannelLabel(channelIndex, name)}
                                      />
                                    </div>
                                    <div className="channelDragWaveformGhost" aria-hidden="true">
                                      {channelReorderActive && (
                                        <ChannelDragWaveformPreview
                                          rowHeight={visibleOuterRowHeights[rowIndex]}
                                          rowTop={visibleChannelLayouts[rowIndex]?.outerTop ?? 0}
                                        />
                                      )}
                                    </div>
                                  </div>
                                )}
                              </Draggable>
                            ))}
                            {droppableProvided.placeholder}
                            {visibleAnalogChannelEntries.map(({ index, settings }, analogRowIndex) => (
                              <div
                                className="channelDragItem analogChannelDragItem"
                                data-analog-channel-index={index}
                                key={`analog-${index}`}
                                style={{ height: visibleAnalogRowHeights[analogRowIndex] }}
                              >
                                <div className="channelLabelCell">
                                  <AnalogChannelLabelRow index={index} settings={settings} />
                                </div>
                                <div className="channelDragWaveformGhost" aria-hidden="true" />
                              </div>
                            ))}
                          </div>
                        )}
                      </StrictModeDroppable>
                    </DragDropContext>
                    {channelContextMenu && (
                      <ChannelContextMenu
                        channelIndex={channelContextMenu.channelIndex}
                        channelLabel={channelLabels[channelContextMenu.channelIndex] ?? `D${channelContextMenu.channelIndex}`}
                        autoLayoutEnabled={!activeSession.manualChannelLayout}
                        channelRows={contextMenuChannelRows}
                        hasCapture={Boolean(activeSession.summary)}
                        hasHiddenChannels={contextMenuChannelRows.some((row) => row.isSelectable && row.isHidden)}
                        interactiveMeasurementVisible={activeSession.showInteractiveMeasurement}
                        onAddAnnotation={() =>
                          addWaveformAnnotation(channelContextMenu.channelIndex, channelContextMenu.sample)
                        }
                        annotationAnchorAvailable={Boolean(activeSession.summary) && !activeSession.busy && !editDisabledReason}
                        trimDisabledReason={trimDisabledReason}
                        onClose={() => setChannelContextMenu(null)}
                        onDeleteDataAfter={() => previewChannelTrim("after")}
                        onDeleteDataBefore={() => previewChannelTrim("before")}
                        onDeleteDataOffscreen={() => previewChannelTrim("offscreen")}
                        onFitAllRows={fitAllRowsToWindowHeight}
                        onHideChannel={() => hideChannelRow(channelContextMenu.channelIndex)}
                        onMatchAllHeights={() => matchAllDigitalChannelHeights(channelContextMenu.channelIndex)}
                        onOpenSettings={() => setPreferencesOpen(true)}
                        onResetChannelNames={resetChannelNames}
                        onScreenshotChannel={() => takeContextScreenshot("channel")}
                        onScreenshotWindow={() => takeContextScreenshot("window")}
                        onShowAllChannels={showAllChannelRows}
                        onSetScreenshotDestination={setScreenshotDestination}
                        onToggleAutoLayout={toggleAutoLayout}
                        onToggleChannelVisibility={toggleChannelRowVisibility}
                        onToggleInteractiveMeasurement={toggleInteractiveMeasurement}
                        refElement={channelContextMenuRef}
                        screenshotDestination={screenshotSettings.destination}
                        x={channelContextMenu.x}
                        y={channelContextMenu.y}
                      />
                    )}
                    <div className="graphViewport">
                      <WaveformCanvas
                        isLive={activeSession.busy}
                        sessionId={activeSession.id}
                        maximumViewportSamples={activeSession.viewportMaxSamples ?? undefined}
                        rowHeights={visibleOuterRowHeights}
                        rowTopInsets={visibleAnalyzerInsets}
                        tile={visibleTile}
                        matchChannelColors={preferences.matchChannelColors}
                        themeRevision={themeRevision}
                        onWidthChange={(width) =>
                          updateSession(activeSession.id, (session) => ({
                            ...session,
                            // Never let a non-finite measurement reach the frame
                            // request: it would serialise to `null` and the backend
                            // would reject every frame, blanking the graph.
                            canvasWidth: Number.isFinite(width) ? Math.max(1, width) : session.canvasWidth,
                          }))
                        }
                        sampleRateHz={activeSession.summary?.metadata.sample_rate_hz ?? activeSession.settings.sample_rate_hz}
                        timeOriginSample={activeSession.summary?.metadata.trigger?.sample_index ?? 0}
                        showInteractiveMeasurement={activeSession.showInteractiveMeasurement}
                        showGridLines={preferences.showGridLines}
                        totalSamples={totalSamples}
                        viewportStart={activeSession.viewportStart}
                        viewportSamples={activeSession.viewportSamples}
                        onOpenContextMenu={({ channelIndex, clientX, clientY, sample }) => {
                          setEditingChannel(null);
                          setChannelContextMenu({
                            channelIndex,
                            sample,
                            source: "graph",
                            x: clientX,
                            y: clientY,
                          });
                        }}
                        onPointerPositionChange={(xRatio) => {
                          graphPointerRatioRef.current = xRatio;
                        }}
                        onViewportChange={(start, samples) => updateViewport(activeSession.id, start, samples)}
                        onViewportInteractionChange={(active) =>
                          setGraphViewportInteraction("waveform", active)
                        }
                      />
                      <AnalogWaveformOverlay
                        analogSampleRateHz={activeSession.deviceSettings.analogSampleRateHz}
                        channels={visibleAnalogChannelEntries}
                        digitalSampleRateHz={activeSession.summary?.metadata.sample_rate_hz ?? activeSession.settings.sample_rate_hz}
                        hasCapture={Boolean(activeSession.summary)}
                        hasDemoData={selected?.kind === "Fake"}
                        isLive={activeSession.busy}
                        layouts={visibleAnalogLayouts}
                        matchChannelColors={preferences.matchChannelColors}
                        themeRevision={themeRevision}
                        onChange={updateAnalogChannel}
                        onViewportChange={(start, samples) => updateViewport(activeSession.id, start, samples)}
                        onViewportInteractionChange={(active) =>
                          setGraphViewportInteraction("waveform", active)
                        }
                        sessionId={activeSession.id}
                        totalSamples={totalSamples}
                        viewportSamples={activeSession.viewportSamples}
                        viewportStart={activeSession.viewportStart}
                      />
                      <AnalyzerBubblesOverlay
                        analyzers={activeSession.analyzers}
                        themeRevision={themeRevision}
                        onGoToFrame={(analyzerId, frameIndex, frame) =>
                          goToAnalyzerFrame(analyzerId, frameIndex, false, frame)
                        }
                        onOpenTableFrame={openAnalyzerTableFrame}
                        onSelectFrame={(analyzerId, frameIndex) =>
                          selectAnalyzerFrame(activeSession.id, analyzerId, frameIndex)
                        }
                        onZoomBubble={zoomAnalyzerBubble}
                        rowHeights={visibleOuterRowHeights}
                        rowTopInsets={visibleAnalyzerInsets}
                        sessionId={activeSession.id}
                        tile={visibleTile}
                        onAnalyzerError={(message) =>
                          updateSession(activeSession.id, (current) => ({ ...current, message }))
                        }
                        viewportSamples={activeSession.viewportSamples}
                        viewportStart={activeSession.viewportStart}
                        visibleChannelIndexes={visibleChannelIndexes}
                      />
                      <WaveformAnnotationsOverlay
                        editToken={workbenchEditToken(activeSession.workbenchSnapshot)}
                        annotations={activeSession.waveformAnnotations ?? []}
                        busy={activeSession.busy || Boolean(editDisabledReason)}
                        onDelete={deleteWaveformAnnotation}
                        onEdit={(annotation) => openWaveformAnnotationEditor(annotation, false)}
                        onMove={moveWaveformAnnotation}
                        onSelect={selectWaveformAnnotation}
                        rowHeights={visibleOuterRowHeights}
                        rowTopInsets={visibleAnalyzerInsets}
                        sampleRateHz={activeSession.summary?.metadata.sample_rate_hz ?? activeSession.settings.sample_rate_hz}
                        selectedId={activeSession.selectedAnnotationId}
                        sessionId={activeSession.id}
                        totalSamples={totalSamples}
                        viewportSamples={activeSession.viewportSamples}
                        viewportStart={activeSession.viewportStart}
                        visibleChannelIndexes={visibleChannelIndexes}
                      />
                      <RangeAnnotationsOverlay annotations={activeSession.workbenchSnapshot?.annotations ?? []} sessionId={activeSession.id}
                        rowHeights={visibleOuterRowHeights} rowTopInsets={visibleAnalyzerInsets} visibleChannelIndexes={visibleChannelIndexes}
                        viewportStart={activeSession.viewportStart} viewportSamples={activeSession.viewportSamples} busy={activeSession.busy}
                        onDelete={(id) => void commitWaveformAnnotationOperations(activeSession, [{ op: "delete", id }])} />
                      <CursorOverlay
                        onUpdateSession={(updater) => updateSession(activeSession.id, updater)}
                        session={activeSession}
                      />
                      <RangeMeasurementsOverlay
                        onOpenExtensions={() => setSelectedPanel("extensions")}
                        onUpdateSession={(updater) => updateSession(activeSession.id, updater)}
                        rowHeights={visibleOuterRowHeights}
                        rowTopInsets={visibleAnalyzerInsets}
                        session={activeSession}
                        tile={visibleTile}
                        visibleChannelIndexes={visibleChannelIndexes}
                      />
                      {activePendingChannelTrim && (
                        <ChannelTrimOverlay
                          range={activePendingChannelTrim.range}
                          sessionId={activeSession.id}
                          viewportSamples={activeSession.viewportSamples}
                          viewportStart={activeSession.viewportStart}
                        />
                      )}
                    </div>
                    {visibleChannelIndexes.map((channelIndex, rowIndex) => (
                      <ChannelResizeHandle
                        channelIndex={channelIndex}
                        height={visibleChannelHeights[rowIndex]}
                        key={channelIndex}
                        onResize={(height) => setChannelHeight(channelIndex, height)}
                        top={Math.min(graphContentHeight - SALEAE_ROW_V2_SPACING_PX,
                          saleaeChannelResizeHandleTop(visibleOuterRowHeights, rowIndex))}
                      />
                    ))}
                    {visibleAnalogChannelEntries.map(({ index, settings }, rowIndex) => (
                      <ChannelResizeHandle
                        channelIndex={index}
                        height={visibleAnalogRowHeights[rowIndex]}
                        key={`analog-resize-${index}`}
                        label={`A${index}`}
                        minHeight={ANALOG_ROW_MIN_HEIGHT_PX}
                        onResize={(height) => updateAnalogChannel(index, { height })}
                        top={Math.min(graphContentHeight - SALEAE_ROW_V2_SPACING_PX, saleaeChannelResizeHandleTop(
                          allVisibleRowHeights,
                          visibleOuterRowHeights.length + rowIndex,
                        ))}
                      />
                    ))}
                  </div>
                </div>

                {activeSession.summary && (
                  <div className="horizontalScrollBar">
                    <StripChartScrollbar
                      onViewportStartChange={(startSample) =>
                        setViewportNow(
                          activeSession.id,
                          startSample,
                          readFrameState(activeSession.id)?.view.samples ?? activeSession.viewportSamples,
                        )
                      }
                      sessionId={activeSession.id}
                      totalSamples={totalSamples}
                      viewportSamples={activeSession.viewportSamples}
                      viewportStart={activeSession.viewportStart}
                    />
                  </div>
                )}
                {activeSession.summary && (
                  <TimingMarkersOverlay
                    editToken={workbenchEditToken(activeSession.workbenchSnapshot)}
                    busy={activeSession.busy}
                    readOnlyReason={editDisabledReason}
                    markers={activeSession.timingMarkers}
                    onChangeMarkers={(updater, token) => void changeTimingMarkers(activeSession.id, updater, token)}
                    onChangePlacement={(updater) =>
                      updateSession(activeSession.id, (session) => ({
                        ...session,
                        timingMarkerPlacement: updater(session.timingMarkerPlacement),
                      }))
                    }
                    onMessage={(message) =>
                      updateSession(activeSession.id, (session) => ({ ...session, message }))
                    }
                    onAddSingleMarker={addSingleMarkerAtSample}
                    onOpenSidebar={() => openSidebarPanel("timingMarkers")}
                    onViewportChange={(start, samples) =>
                      stepViewport(
                        activeSession.id,
                        {
                          duration_ms: zoomAnimationDurationMs(),
                          kind: "animate_to",
                          samples,
                          start_sample: start,
                        },
                        start,
                        samples,
                      )
                    }
                    placement={activeSession.timingMarkerPlacement}
                    rowHeights={visibleOuterRowHeights}
                    rowTopInsets={visibleAnalyzerInsets}
                    sampleRateHz={activeSession.summary.metadata.sample_rate_hz}
                    sessionId={activeSession.id}
                    tile={visibleTile}
                    totalSamples={totalSamples}
                    viewportSamples={activeSession.viewportSamples}
                    viewportStart={activeSession.viewportStart}
                    viewportInteracting={graphViewportInteracting}
                  />
                )}
                {activeSession.annotationEditor && (
                  <WaveformAnnotationEditor
                    annotation={activeSession.annotationEditor.annotation}
                    channelLabel={
                      channelLabels[activeSession.annotationEditor.annotation.channel] ??
                      `D${activeSession.annotationEditor.annotation.channel}`
                    }
                    isNew={activeSession.annotationEditor.isNew}
                    onClose={closeWaveformAnnotationEditor}
                    onDelete={() => {
                      const pending = activeSession.annotationEditor;
                      if (pending) deleteWaveformAnnotation(pending.annotation.id);
                    }}
                    onSave={saveWaveformAnnotation}
                    sampleRateHz={activeSession.summary?.metadata.sample_rate_hz ?? activeSession.settings.sample_rate_hz}
                    totalSamples={totalSamples}
                  />
                )}
              </>
            ) : (
              <DeviceStartScreen
                busy={false}
                devices={devices}
                onCreateSessionWithDevice={createSessionFromStartScreen}
                onOpenCapture={handleOpen}
                onRefreshDevices={refreshDevices}
                onRequestDevice={isWebUsbRuntime() ? handleRequestWebUsbDevice : undefined}
                showCaptureImport={!isWebUsbRuntime()}
                onSelectDevice={setSelectedDeviceForActive}
                selectedDevice={selectedDevice}
                desktopRemoteClient={
                  !remote && isTauriRuntime()
                    ? {
                        connectedHosts: connectedDesktopHostSummaries,
                        onConnectedInWindow: handleConnectDesktopRemote,
                        onDisconnectHost: handleDisconnectDesktopRemote,
                      }
                    : undefined
                }
              />
            )}
          </section>

          <RightSidebar
            availableAnalyzers={availableAnalyzers}
            devices={sidebarDevices}
            standaloneRemote={Boolean(remote)}
            remote={activeRemote ? { captureDisabledReason, editDisabledReason } : undefined}
            hostTools={{
              extensions,
              logStatus,
              onChangeExtensions: setExtensions,
              onClearLogs: handleClearLogs,
              onCopyLogFiles: handleCopyLogFiles,
              onCopyLogs: handleCopyLogs,
              onSaveLogs: handleSaveLogs,
              onNotify: (message) => {
                if (activeSession) updateSession(activeSession.id, (session) => ({ ...session, message }));
                else setStartupMessage(message);
              },
              desktopRemoteClient:
                !remote && isTauriRuntime()
                  ? {
                      initialTab: remotePanelInitialTab,
                      connectedHosts: connectedDesktopHostSummaries,
                      onConnectedInWindow: handleConnectDesktopRemote,
                      onDisconnectHost: handleDisconnectDesktopRemote,
                    }
                  : undefined,
            }}
            onChangePreferences={(updater) => setPreferences(updater)}
            onOpenPreferences={() => setPreferencesOpen(true)}
            onAddAnalyzer={handleAddAnalyzer}
            onAddRangeMeasurement={handleAddRangeMeasurement}
            onAddMarkerPair={handleAddMarkerPair}
            onAddSingleMarker={handleAddSingleMarker}
            onChangeTimingMarkers={(updater, token) => activeSession && void changeTimingMarkers(activeSession.id, updater, token)}
            onUndoAnnotations={() => activeSession && void undoAnnotations(activeSession.id)}
            onDecodeAnalyzer={(analyzerId) => activeSession && handleDecodeAnalyzer(activeSession.id, analyzerId)}
            onEditAnalyzer={beginEditAnalyzer}
            onGoToAnalyzerFrame={(analyzerId, frameIndex, zoom, frame) =>
              goToAnalyzerFrame(analyzerId, frameIndex, zoom, frame)
            }
            onRefreshDevices={refreshDevices}
            onSelectDevice={setSelectedDeviceForActive}
            onSelectPanel={toggleSidebarPanel}
            onSidebarPanelWidthChange={(width) => setSidebarPanelWidth(clampSidebarPanelWidth(width))}
            onUpdateSession={updateActiveSessionFromUi}
            onUpdateSettings={updateActiveSettings}
            onViewportChange={(start, samples) => {
              if (activeSession) {
                stepViewport(
                  activeSession.id,
                  {
                    duration_ms: zoomAnimationDurationMs(),
                    kind: "animate_to",
                    samples,
                    start_sample: start,
                  },
                  start,
                  samples,
                );
              }
            }}
            preferences={preferences}
            selectedDevice={selectedDevice}
            selectedCapabilities={selectedCapabilities}
            selectedPanel={selectedPanel}
            sidebarPanelWidth={sidebarPanelWidth}
            session={activeSession}
          />
        </section>

        {activePendingChannelTrim && activeSession && (
          <ChannelTrimDialog
            mode={activePendingChannelTrim.mode}
            onCancel={cancelPendingChannelTrim}
            onConfirm={() => void confirmPendingChannelTrim()}
            range={activePendingChannelTrim.range}
            sampleRateHz={activeSession.summary?.metadata.sample_rate_hz}
          />
        )}
        {screenshotNotification && (
          <ScreenshotToast
            actions={screenshotNotification.actions}
            body={screenshotNotification.body}
            heading={screenshotNotification.heading}
            onClose={() => setScreenshotNotification(null)}
            type={screenshotNotification.type}
          />
        )}
        {analyzerInEdit?.analyzer.hla && analyzerEditSession && (
          <HlaSettingsDialog analyzer={analyzerInEdit.analyzer} analyzers={analyzerEditSession.analyzers}
            sessionId={analyzerEditSession.id}
            onCancel={() => setAnalyzerInEdit(null)} onSave={saveAnalyzerSettings} />
        )}
        {analyzerInEdit && !analyzerInEdit.analyzer.hla && analyzerEditSession && (
          <AnalyzerSettingsDialog
            analyzer={analyzerInEdit.analyzer}
            capturedChannelCount={analyzerEditSession.summary?.metadata.channel_count ?? 0}
            channelEnabled={analyzerEditSession.deviceSettings.digitalChannels}
            channelLabels={
              channelLabelsForCount(
                captureChannelLimit(analyzerEditSession),
                analyzerEditSession.channelLabels,
              )
            }
            onCancel={() => setAnalyzerInEdit(null)}
            onSave={saveAnalyzerSettings}
          />
        )}

        {saveSession && <CaptureSaveDialog name={saveSession.name} onClose={() => setSaveSessionId(null)} onSave={(filename) => {
          setSaveSessionId(null);
          if (remoteOnline && saveSession.summary && !saveSession.busy) void saveSessionToPath(saveSession, filename);
        }} />}
        {convertDialogOpen && (
          <CaptureConvertDialog
            initialInputPath={activeSession?.sourcePath ?? null}
            onClose={() => setConvertDialogOpen(false)}
            onOpenConverted={(convertedPath) => {
              void openCaptureFromPath(convertedPath);
            }}
          />
        )}
        {preferencesOpen && (
          <PreferencesDialog
            onChange={setPreferences}
            onClose={() => { setThemePreview(null); setPreferencesOpen(false); }}
            preferences={preferences}
            themeLibrary={themeLibrary}
            channelContext={themeChannelContext}
            onSaveThemes={saveCustomThemes}
            onPreviewTheme={setThemePreview}
          />
        )}

        <BottomBar
          activeSessionId={activeSessionId}
          devices={devices}
          remoteHosts={!remote ? connectedDesktopHostSummaries : []}
          onOpenRemoteConnect={
            !remote && isTauriRuntime()
              ? () => {
                  setFooterPopover(null);
                  setRemotePanelInitialTab("connect");
                  setSelectedPanel("remote");
                }
              : undefined
          }
          remote={Boolean(remote)}
          editDisabledReason={editDisabledReason}
          footerPopover={footerPopover}
          onCloseSession={closeSession}
          onCreateSession={createSessionFromFooter}
          onDuplicateSession={duplicateSessionSetup}
          onRefreshDevices={refreshDevices}
          onRenameSession={(sessionId, name) => {
            const sessionRemote = remoteRuntimeForSession(sessionId);
            updateSession(sessionId, (session) =>
              (sessionRemote ? editDisabledReason : session.readOnly) ? session : { ...session, name: name.trim() ? name : session.name },
            );
          }}
          onSelectDevice={setSelectedDeviceForActive}
          onSelectSession={setActiveSessionId}
          onChangeLocale={(locale) => setPreferences((current) => ({ ...current, locale }))}
          onSetFooterPopover={setFooterPopover}
          onZoomFit={fitViewport}
          onZoomIn={() => zoomViewport(0.5)}
          onZoomOut={() => zoomViewport(2)}
          progressPercent={progressPercent}
          refElement={footerRef}
          selectedDevice={selectedDevice}
          selectedDeviceReady={Boolean(selected?.ready)}
          sessions={sessions}
          status={activeMessage}
          summary={activeSession?.summary ?? null}
          zoomLabel={zoomLabel}
        />
      </section>
      {!isWebUsbRuntime() && !remote && <FloatingTerminal />}
    </main>
  );
}

function StrictModeDroppable({ children, ...props }: DroppableProps) {
  const [enabled, setEnabled] = useState(false);

  useEffect(() => {
    const frame = window.requestAnimationFrame(() => setEnabled(true));
    return () => {
      window.cancelAnimationFrame(frame);
      setEnabled(false);
    };
  }, []);

  if (!enabled) return null;
  return <Droppable {...props}>{children}</Droppable>;
}

function ChannelLabelRow({
  analyzers,
  dragHandleProps,
  index,
  isDragging,
  isEditing,
  isEnabled,
  isTrigger,
  label,
  onContextMenu,
  onEditEnd,
  onEditStart,
  onRename,
}: {
  analyzers: UiAnalyzerInstance[];
  dragHandleProps: DraggableProvidedDragHandleProps | null | undefined;
  index: number;
  isDragging: boolean;
  isEditing: boolean;
  isEnabled: boolean;
  isTrigger: boolean;
  label: string;
  onContextMenu: (event: ReactMouseEvent<HTMLDivElement>) => void;
  onEditEnd: () => void;
  onEditStart: () => void;
  onRename: (name: string) => void;
}) {
  const [draft, setDraft] = useState(label);
  const inputRef = useRef<HTMLInputElement>(null);
  const analyzerRoleRows = useMemo(
    () =>
      analyzers.flatMap((analyzer) =>
        analyzerChannelRoles(analyzer)
          .filter((role) => role.channel === index)
          .map((role) => ({
            color: analyzer.color,
            id: `${analyzer.id}-${role.title}`,
            label: analyzerChannelRoleLabel(analyzer, role),
          })),
      ),
    [analyzers, index],
  );

  useEffect(() => {
    if (!isEditing) {
      setDraft(label);
      return;
    }
    const frame = window.requestAnimationFrame(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    });
    return () => window.cancelAnimationFrame(frame);
  }, [isEditing, label]);

  function commit() {
    onRename(draft);
    onEditEnd();
  }

  function handleKeyDown(event: ReactKeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      setDraft(label);
      onEditEnd();
    }
  }

  return (
    <div
      className={["channelRow", isEnabled ? "" : "disabled", isTrigger ? "triggerChannel" : "", isDragging ? "reordering" : ""].filter(Boolean).join(" ")}
      data-channel-index={index}
      {...dragHandleProps}
      onContextMenu={onContextMenu}
      onDoubleClick={onEditStart}
      role="button"
      style={
        {
          "--channel-color": saleaeLegacyChannelColor(index),
        } as CSSProperties
      }
      tabIndex={0}
      title={`${label} - double click to rename`}
    >
      <DigitalChannelLabel
        index={index}
        isTrigger={isTrigger}
        label={isEditing ? (
          <input
            aria-label={`Rename D${index}`}
            className="channelNameInput"
            onBlur={commit}
            onChange={(event) => setDraft(event.target.value)}
            onClick={(event) => event.stopPropagation()}
            onKeyDown={handleKeyDown}
            ref={inputRef}
            value={draft}
          />
        ) : <strong>{label}</strong>}
      >
        {analyzerRoleRows.length > 0 && (
          <span className="channelAnalyzerSubtitle">
            {analyzerRoleRows.map((row) => (
              <span className="channelAnalyzerSubtitleRow" key={row.id}>
                <span className="channelAnalyzerSquare" style={{ background: row.color }} />
                <span>{row.label}</span>
              </span>
            ))}
          </span>
        )}
      </DigitalChannelLabel>
    </div>
  );
}

function AnalogChannelLabelRow({
  index,
  settings,
}: {
  index: number;
  settings: UiAnalogChannelSettings;
}) {
  return (
    <div
      className="analogChannelLabelRow"
      style={{ "--analog-channel-color": saleaeLegacyChannelColor(index, "A") } as CSSProperties}
      title={`${settings.label} analog channel`}
    >
      <span className="analogChannelRail">
        <span className="analogChannelBadge">{index}</span>
        <span className="analogChannelRailTicks" aria-hidden="true" />
      </span>
      <span className="channelText">
        <strong>{settings.label}</strong>
        <small>A{index} · Analog</small>
      </span>
    </div>
  );
}

function ChannelDragWaveformPreview({ rowHeight, rowTop }: { rowHeight: number; rowTop: number }) {
  const previewRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const preview = previewRef.current;
    const source = document.querySelector<HTMLCanvasElement>(".graphViewport .waveform-canvas");
    if (!preview || !source) return;

    const sourceRect = source.getBoundingClientRect();
    if (sourceRect.width <= 0 || sourceRect.height <= 0) return;
    const scaleX = source.width / sourceRect.width;
    const scaleY = source.height / sourceRect.height;
    const sourceY = Math.max(0, Math.round(rowTop * scaleY));
    const sourceHeight = Math.max(1, Math.min(source.height - sourceY, Math.round(rowHeight * scaleY)));

    preview.width = Math.max(1, Math.round(sourceRect.width * scaleX));
    preview.height = sourceHeight;
    const context = preview.getContext("2d");
    context?.drawImage(
      source,
      0,
      sourceY,
      source.width,
      sourceHeight,
      0,
      0,
      preview.width,
      preview.height,
    );
  }, [rowHeight, rowTop]);

  return <canvas className="channelDragWaveformPreview" ref={previewRef} />;
}

function ChannelResizeHandle({
  channelIndex,
  height,
  label,
  minHeight = SALEAE_DIGITAL_ROW_V2_MIN_HEIGHT_PX,
  onResize,
  top,
}: {
  channelIndex: number;
  height: number;
  label?: string;
  minHeight?: number;
  onResize: (height: number) => void;
  top: number;
}) {
  const dragRef = useRef<{ pointerId: number; startHeight: number; startY: number } | null>(null);

  function finishDrag(event: ReactPointerEvent<HTMLDivElement>) {
    if (!dragRef.current || dragRef.current.pointerId !== event.pointerId) return;
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }

  return (
    <div
      aria-label={`Resize ${label ?? `D${channelIndex}`} height`}
      aria-orientation="horizontal"
      aria-valuemin={minHeight}
      aria-valuenow={Math.round(height)}
      className="channelResizeHandle"
      onPointerCancel={finishDrag}
      onPointerDown={(event) => {
        event.preventDefault();
        event.stopPropagation();
        event.currentTarget.setPointerCapture(event.pointerId);
        dragRef.current = {
          pointerId: event.pointerId,
          startHeight: height,
          startY: event.clientY,
        };
      }}
      onPointerMove={(event) => {
        const drag = dragRef.current;
        if (!drag || drag.pointerId !== event.pointerId) return;
        event.preventDefault();
        onResize(Math.max(minHeight, drag.startHeight + event.clientY - drag.startY));
      }}
      onPointerUp={finishDrag}
      role="separator"
      style={{ top, height: SALEAE_ROW_V2_SPACING_PX }}
      tabIndex={0}
      title={`Drag to resize ${label ?? `D${channelIndex}`}`}
    />
  );
}

function ChannelTrimOverlay({
  range,
  sessionId,
  viewportSamples: viewportSamplesProp,
  viewportStart: viewportStartProp,
}: {
  range: ChannelTrimPreview;
  sessionId: string;
  viewportSamples: number;
  viewportStart: number;
}) {
  // The frame loop owns the viewport once it has a ready frame and the session
  // store freezes, so the trim stripes have to be placed against the live view.
  const frameState = useSessionFrameState(sessionId);
  const live = frameState?.ready ? frameState : null;
  const viewportStart = live?.view.start_sample ?? viewportStartProp;
  const viewportSamples = live?.view.samples ?? viewportSamplesProp;
  const scale = 100 / Math.max(1, viewportSamples);
  const leftWidth =
    range.trimBefore === undefined
      ? 0
      : Math.max(0, Math.min(100, (range.trimBefore - viewportStart) * scale));
  const rightWidth =
    range.trimAfter === undefined
      ? 0
      : Math.max(0, Math.min(100, (viewportStart + viewportSamples - range.trimAfter) * scale));

  return (
    <div className="channelTrimOverlay" aria-hidden="true">
      {leftWidth > 0 && <div className="channelTrimStripe left" style={{ width: `${leftWidth}%` }} />}
      {rightWidth > 0 && <div className="channelTrimStripe right" style={{ width: `${rightWidth}%` }} />}
    </div>
  );
}

function ScreenshotToast({
  actions,
  body,
  heading,
  onClose,
  type,
}: {
  actions?: ScreenshotNotificationAction[];
  body: string;
  heading: string;
  onClose: () => void;
  type: "error" | "success";
}) {
  const { t } = useTranslation();
  return createPortal(
    <section className={`screenshotToast ${type}`} role="status" aria-live="polite" data-testid="app-toast">
      <div className="screenshotToastIcon" aria-hidden="true">
        {type === "success" ? <Check size={14} /> : <X size={14} />}
      </div>
      <div className="screenshotToastCopy">
        <h2>{heading}</h2>
        <p>{body}</p>
        {actions && actions.length > 0 && (
          <div className="screenshotToastActions">
            {actions.map((action) => (
              <button
                key={action.label}
                type="button"
                className={`screenshotToastActionButton ${action.primary ? "primary" : ""}`}
                onClick={action.onClick}
              >
                {action.label}
              </button>
            ))}
          </div>
        )}
      </div>
      <button aria-label={t("dismissScreenshotNotification")} onClick={onClose} type="button">
        <X size={14} />
      </button>
    </section>,
    document.body,
  );
}

function ChannelTrimDialog({
  mode,
  onCancel,
  onConfirm,
  range,
  sampleRateHz,
}: {
  mode: ChannelDeleteDataMode;
  onCancel: () => void;
  onConfirm: () => void;
  range: ChannelTrimPreview;
  sampleRateHz?: number;
}) {
  const { t } = useTranslation();
  const keptSamples = Math.max(0, range.trimEnd - range.trimStart);
  const modeLabel =
    mode === "before"
      ? t("deleteDataRangeBefore")
      : mode === "after"
        ? t("deleteDataRangeAfter")
        : t("deleteDataOutside");
  const duration = sampleRateHz && sampleRateHz > 0
    ? formatTrimDuration(keptSamples / sampleRateHz)
    : null;

  useEffect(() => {
    const handleKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onCancel]);

  return createPortal(
    <div
      className="trimDialogLayer"
      onMouseDown={(event) => event.target === event.currentTarget && onCancel()}
      role="presentation"
    >
      <section
        className="trimDialog"
        onMouseDown={(event) => event.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-labelledby="trim-dialog-title"
      >
        <header className="trimDialogHeader">
          <h2 id="trim-dialog-title">{t("deleteData")}</h2>
          <button aria-label={t("cancelDeleteData")} onClick={onCancel} type="button">
            <X size={16} />
          </button>
        </header>
        <div className="trimDialogContent">
          <h3>{t("deleteDataConfirm")}</h3>
          <p>{t("deleteDataWarning")}</p>
          <p className="trimDialogDetail">
            {duration
              ? t("deleteDataRemainsDuration", { duration, range: modeLabel })
              : t("deleteDataRemainsSamples", { count: formatSamples(keptSamples), range: modeLabel })}
          </p>
        </div>
        <footer className="trimDialogActions">
          <button className="trimDialogButton transparent" onClick={onCancel} type="button">
            {t("cancel")}
          </button>
          <button className="trimDialogButton primary" onClick={onConfirm} type="button">
            {t("yesDelete")}
          </button>
        </footer>
      </section>
    </div>,
    document.body,
  );
}

function formatTrimDuration(seconds: number) {
  const absolute = Math.abs(seconds);
  if (absolute >= 1) return `${trimCompactNumber(seconds)} s`;
  if (absolute >= 1e-3) return `${trimCompactNumber(seconds * 1e3)} ms`;
  if (absolute >= 1e-6) return `${trimCompactNumber(seconds * 1e6)} us`;
  return `${trimCompactNumber(seconds * 1e9)} ns`;
}

function trimCompactNumber(value: number) {
  return Number(value.toFixed(3)).toString();
}

function screenshotNotificationBody(message: string) {
  if (message === "Screenshot copied to clipboard") return "Screenshot copied to clipboard.";
  const saved = message.match(/^Screenshot saved as (.+)$/);
  if (saved) return `"${saved[1]}" saved to disk.`;
  return message;
}

function resolveChannelScreenshotRect(
  channelIndex: number,
  rowIndex: number,
  fallback: {
    analyzerInset: number;
    fallbackHeight: number;
    fallbackTop?: number;
  },
): ScreenshotCaptureRect | null {
  const graphViewport = document.querySelector<HTMLElement>(".graphViewport");
  const viewportRect = graphViewport?.getBoundingClientRect();
  if (!graphViewport || !viewportRect) return null;

  const selector = `.waveformRowHitTarget[data-channel-index="${channelIndex}"]`;
  const hitTarget = graphViewport.querySelector<HTMLElement>(selector);
  const hitTargetRect = hitTarget?.getBoundingClientRect();
  if (hitTargetRect && hitTargetRect.width > 0 && hitTargetRect.height > 0) {
    return {
      x: viewportRect.left,
      y: hitTargetRect.top,
      width: viewportRect.width,
      height: hitTargetRect.height,
    };
  }

  const labelRow = document.querySelector<HTMLElement>(
    `.channelDragItem[data-channel-index="${channelIndex}"]`,
  );
  const labelRect = labelRow?.getBoundingClientRect();
  if (labelRect && labelRect.height > 0) {
    return {
      x: viewportRect.left,
      y: labelRect.top + fallback.analyzerInset,
      width: viewportRect.width,
      height: Math.max(1, Math.min(fallback.fallbackHeight, labelRect.height - fallback.analyzerInset)),
    };
  }

  const top = fallback.fallbackTop ?? rowIndex * fallback.fallbackHeight;
  return {
    x: viewportRect.left,
    y: viewportRect.top + top + fallback.analyzerInset,
    width: viewportRect.width,
    height: fallback.fallbackHeight,
  };
}

function showScreenshotCaptureFeedback(
  rect: ScreenshotCaptureRect,
  target: "channel" | "window",
  visibleMs: number,
) {
  document.querySelectorAll(".screenshotCaptureFeedback").forEach((element) => element.remove());
  const element = document.createElement("div");
  element.className = `screenshotCaptureFeedback ${target}`;
  element.style.height = `${rect.height}px`;
  element.style.left = `${rect.x}px`;
  element.style.top = `${rect.y}px`;
  element.style.width = `${rect.width}px`;
  document.body.appendChild(element);
  window.setTimeout(() => element.remove(), visibleMs);
}

function ChannelContextMenu({
  autoLayoutEnabled,
  channelIndex,
  channelLabel,
  channelRows,
  hasCapture,
  hasHiddenChannels,
  interactiveMeasurementVisible,
  onClose,
  annotationAnchorAvailable,
  onAddAnnotation,
  onDeleteDataAfter,
  onDeleteDataBefore,
  onDeleteDataOffscreen,
  onFitAllRows,
  onHideChannel,
  onMatchAllHeights,
  onOpenSettings,
  onResetChannelNames,
  onScreenshotChannel,
  onScreenshotWindow,
  onSetScreenshotDestination,
  onShowAllChannels,
  onToggleAutoLayout,
  onToggleChannelVisibility,
  onToggleInteractiveMeasurement,
  refElement,
  screenshotDestination,
  trimDisabledReason,
  x,
  y,
}: {
  autoLayoutEnabled: boolean;
  channelIndex: number;
  channelLabel: string;
  channelRows: { index: number; isHidden: boolean; isSelectable: boolean; label: string }[];
  hasCapture: boolean;
  hasHiddenChannels: boolean;
  interactiveMeasurementVisible: boolean;
  onClose: () => void;
  annotationAnchorAvailable: boolean;
  onAddAnnotation: () => void;
  onDeleteDataAfter: () => void;
  onDeleteDataBefore: () => void;
  onDeleteDataOffscreen: () => void;
  onFitAllRows: () => void;
  onHideChannel: () => void;
  onMatchAllHeights: () => void;
  onOpenSettings: () => void;
  onResetChannelNames: () => void;
  onScreenshotChannel: () => void;
  onScreenshotWindow: () => void;
  onSetScreenshotDestination: (destination: ScreenshotDestination) => void;
  onShowAllChannels: () => void;
  onToggleAutoLayout: () => void;
  onToggleChannelVisibility: (channelIndex: number) => void;
  onToggleInteractiveMeasurement: () => void;
  refElement: RefObject<HTMLDivElement>;
  screenshotDestination: ScreenshotDestination;
  trimDisabledReason?: string;
  x: number;
  y: number;
}) {
  const { t } = useTranslation("channelMenu");
  const { t: annotationT } = useTranslation("annotations");
  const menuWidth = 286;
  const submenuWidth = 286;
  const opensLeft = typeof window !== "undefined" && x + menuWidth + submenuWidth + 12 > window.innerWidth;
  const menuLeft =
    typeof window === "undefined" ? x : Math.max(8, Math.min(x, window.innerWidth - menuWidth - 8));
  const menuTop = typeof window === "undefined" ? y : Math.max(8, Math.min(y, window.innerHeight - 540));

  function run(action: () => void, close = true) {
    action();
    if (close) onClose();
  }

  const screenshotDestinationLabel =
    screenshotDestination === "File" ? t("saveToFile") : t("copyToClipboard");

  return (
    <div
      className={`channelContextMenu saleaeContextMenu ${opensLeft ? "submenuLeft" : ""}`}
      onContextMenu={(event) => event.preventDefault()}
      ref={refElement}
      role="menu"
      style={{ left: menuLeft, top: menuTop }}
    >
      <ChannelMenuSelectionItem
        label={t("resizeAllToMatch")}
        onClick={() => run(onMatchAllHeights)}
        tooltip={t("resizeAllToMatchHint", { channel: channelIndex })}
      />
      <ChannelMenuSelectionItem
        label={t("fitAllRows")}
        onClick={() => run(onFitAllRows)}
        tooltip={t("fitAllRowsHint")}
      />
      <ChannelMenuSelectionItem
        label={t("autoLayout")}
        onClick={() => run(onToggleAutoLayout)}
        selected={autoLayoutEnabled}
        tooltip={t("autoLayoutHint")}
      />
      <ChannelMenuSeparator />
      <ChannelMenuSelectionItem
        label={t("showInteractiveMeasurement")}
        onClick={() => run(onToggleInteractiveMeasurement, false)}
        selected={interactiveMeasurementVisible}
        tooltip={t("showInteractiveMeasurementHint")}
      />
      <ChannelMenuSeparator />
      {annotationAnchorAvailable && (
        <ChannelMenuSelectionItem
          label={annotationT("add")}
          onClick={() => run(onAddAnnotation)}
          tooltip={annotationT("addHint")}
        />
      )}
      {isChannelDeleteDataVisible(hasCapture) && (
        <>
          {trimDisabledReason ? <ChannelMenuSelectionItem disabled label={t("deleteData")} tooltip={trimDisabledReason} onClick={onClose} /> : (
            <ChannelMenuSubmenu label={t("deleteData")}>
              <ChannelMenuSelectionItem label={t("deleteBefore")} onClick={() => run(onDeleteDataBefore)} />
              <ChannelMenuSelectionItem label={t("deleteAfter")} onClick={() => run(onDeleteDataAfter)} />
              <ChannelMenuSelectionItem label={t("deleteOffScreen")} onClick={() => run(onDeleteDataOffscreen)} />
            </ChannelMenuSubmenu>
          )}
          <ChannelMenuSeparator />
        </>
      )}
      <ChannelMenuSelectionItem label={t("hideChannel")} onClick={() => run(onHideChannel)} />
      <ChannelMenuSubmenu label={t("showHideChannels")}>
        <ChannelMenuItem
          disabled={!hasHiddenChannels}
          label={t("showAllChannels")}
          onClick={() => run(onShowAllChannels, false)}
        />
        <ChannelMenuSeparator />
        <div className="channelVisibilityRows">
          {channelRows.map((row) => (
            <ChannelMenuSelectionItem
              disabled={!row.isSelectable}
              key={row.index}
              label={`${row.index}. ${row.label}`}
              onClick={() => run(() => onToggleChannelVisibility(row.index), false)}
              selected={row.isSelectable && !row.isHidden}
            />
          ))}
        </div>
      </ChannelMenuSubmenu>
      <ChannelMenuSeparator />
      <ChannelMenuSelectionItem
        label={t("resetChannelNames")}
        onClick={() => run(onResetChannelNames)}
        tooltip={t("resetChannelNamesHint")}
      />
      <ChannelMenuSeparator />
      <ChannelMenuSelectionItem label={t("settings")} onClick={() => run(onOpenSettings)} />
      <ChannelMenuSeparator />
      <ChannelMenuSelectionItem
        label={t("screenshotChannel", { label: channelLabel })}
        onClick={() => run(onScreenshotChannel)}
      />
      <ChannelMenuSelectionItem
        label={t("screenshotWindow")}
        onClick={() => run(onScreenshotWindow)}
      />
      <ChannelMenuSubmenu label={t("screenshotDestination", { destination: screenshotDestinationLabel })}>
        <ChannelMenuSelectionItem
          label={t("saveToFile")}
          onClick={() => run(() => onSetScreenshotDestination("File"), false)}
          selected={screenshotDestination === "File"}
        />
        <ChannelMenuSelectionItem
          label={t("copyToClipboard")}
          onClick={() => run(() => onSetScreenshotDestination("Clipboard"), false)}
          selected={screenshotDestination === "Clipboard"}
        />
      </ChannelMenuSubmenu>
    </div>
  );
}

function ChannelMenuSubmenu({
  children,
  disabled = false,
  label,
  tooltip,
}: {
  children: ReactNode;
  disabled?: boolean;
  label: string;
  tooltip?: string;
}) {
  return (
    <div className={`channelContextSubmenu ${disabled ? "disabled" : ""}`} role="none">
      <button
        className="channelContextItem selectable submenuTrigger"
        data-tooltip={tooltip}
        disabled={disabled}
        role="menuitem"
        type="button"
      >
        <span className="channelContextCheckmark" />
        <span className="channelContextLabel">{label}</span>
        <ChevronRight aria-hidden size={14} />
      </button>
      {!disabled && (
        <div className="channelContextSubmenuPanel" role="menu">
          {children}
        </div>
      )}
    </div>
  );
}

function ChannelMenuItem({
  disabled = false,
  label,
  onClick,
  shortcut,
  tooltip,
}: {
  disabled?: boolean;
  label: string;
  onClick: () => void;
  shortcut?: string;
  tooltip?: string;
}) {
  return (
    <button
      className="channelContextItem"
      data-tooltip={tooltip}
      disabled={disabled}
      onClick={(event) => {
        event.stopPropagation();
        if (!disabled) onClick();
      }}
      role="menuitem"
      type="button"
    >
      <span className="channelContextLabel">{label}</span>
      {shortcut && <span className="channelContextShortcut">{shortcut}</span>}
    </button>
  );
}

function ChannelMenuSelectionItem({
  disabled = false,
  label,
  onClick,
  selected = false,
  shortcut,
  tooltip,
}: {
  disabled?: boolean;
  label: string;
  onClick: () => void;
  selected?: boolean;
  shortcut?: string;
  tooltip?: string;
}) {
  return (
    <button
      className={`channelContextItem selectable ${selected ? "selected" : ""}`}
      data-tooltip={tooltip}
      disabled={disabled}
      onClick={(event) => {
        event.stopPropagation();
        if (!disabled) onClick();
      }}
      role="menuitemcheckbox"
      aria-checked={selected}
      type="button"
    >
      <span className="channelContextCheckmark">{selected && <Check aria-hidden size={12} />}</span>
      <span className="channelContextLabel">{label}</span>
      {shortcut && <span className="channelContextShortcut">{shortcut}</span>}
    </button>
  );
}

function ChannelMenuSeparator() {
  return <div className="channelContextSeparator" role="separator" />;
}

export function CursorOverlay({
  onUpdateSession,
  session,
}: {
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  session: UiSession;
}) {
  const { t: overlayT } = useTranslation("overlays");
  // The frame loop owns the viewport once it has a ready frame, and the session
  // store stops being updated while it does; map the cursor lines from the live
  // view so they stay anchored under a wired loop.
  const frameState = useSessionFrameState(session.id);
  const live = frameState?.ready ? frameState : null;
  const viewportStart = live?.view.start_sample ?? session.viewportStart;
  const viewportSamples = live?.view.samples ?? session.viewportSamples;
  const dragRef = useRef<"x1Sample" | "x2Sample" | null>(null);
  const totalSamples = session.summary?.metadata.sample_count ?? 0;
  if (!session.cursorState.visible || !session.summary || totalSamples <= 0) return null;

  function sampleToPercent(sample: number) {
    const ratio = (sample - viewportStart) / Math.max(1, viewportSamples);
    return Math.max(0, Math.min(1, ratio)) * 100;
  }

  function updateCursorFromClientX(clientX: number, host: HTMLElement) {
    const key = dragRef.current;
    if (!key) return;
    const rect = host.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    const sample = Math.round(viewportStart + ratio * viewportSamples);
    const nextSample = Math.max(0, Math.min(totalSamples - 1, sample));
    onUpdateSession((current) => ({
      ...current,
      cursorState: { ...current.cursorState, [key]: nextSample },
    }));
  }

  function handlePointerDown(key: "x1Sample" | "x2Sample", event: ReactPointerEvent<HTMLButtonElement>) {
    const host = event.currentTarget.parentElement;
    if (!host) return;
    dragRef.current = key;
    event.currentTarget.setPointerCapture(event.pointerId);
    event.stopPropagation();
    updateCursorFromClientX(event.clientX, host);
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLButtonElement>) {
    const host = event.currentTarget.parentElement;
    if (!host || !dragRef.current) return;
    event.stopPropagation();
    updateCursorFromClientX(event.clientX, host);
  }

  function handlePointerUp(event: ReactPointerEvent<HTMLButtonElement>) {
    dragRef.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
    event.stopPropagation();
  }

  return (
    <div className="cursorOverlay" aria-hidden="false">
      {(["x1Sample", "x2Sample"] as const).map((key, index) => {
        const label = index === 0 ? "x1" : "x2";
        const sample = session.cursorState[key];
        return (
          <button
            aria-label={overlayT("cursorAria", { label })}
            className={`xCursorLine ${label}`}
            key={key}
            onPointerDown={(event) => handlePointerDown(key, event)}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onPointerCancel={handlePointerUp}
            style={{ left: `${sampleToPercent(sample)}%` }}
            type="button"
          >
            <span>{label}</span>
          </button>
        );
      })}
    </div>
  );
}

export function RangeMeasurementsOverlay({
  onOpenExtensions,
  snapToHost = true,
  onUpdateSession,
  rowHeights,
  rowTopInsets,
  session,
  tile,
  visibleChannelIndexes,
}: {
  onOpenExtensions: () => void;
  snapToHost?: boolean;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  rowHeights: number[];
  rowTopInsets: number[];
  session: UiSession;
  tile: WaveformTile | null;
  visibleChannelIndexes: number[];
}) {
  const { t: overlayT } = useTranslation("overlays");
  const dragRef = useRef<{ edge: "start" | "end"; id: string } | null>(null);
  const placementDragRef = useRef<{ channelIndex: number; pointerId: number; startSample: number; startX: number } | null>(null);
  const lastPlacementPointerRef = useRef<{ x: number; y: number } | null>(null);
  const rangeSnapRequestRef = useRef(0);
  const totalSamples = session.summary?.metadata.sample_count ?? 0;
  // The frame loop owns the viewport once it has a ready frame, and the React
  // session store stops being updated while it does. Mapping sample<->pixel
  // from the store is what made a placed region scroll with the waveform
  // instead of staying anchored to its samples.
  const frameState = useSessionFrameState(session.id);
  const live = frameState?.ready ? frameState : null;
  const viewportStart = live?.view.start_sample ?? session.viewportStart;
  const viewportSamples = live?.view.samples ?? session.viewportSamples;
  const rowLayout = useMemo(
    () => getSaleaeGraphChannelLayout(rowHeights, visibleChannelIndexes.length, 1, rowTopInsets),
    [rowHeights, rowTopInsets, visibleChannelIndexes.length],
  );

  useEffect(() => {
    if (!session.rangePlacement) return;
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      placementDragRef.current = null;
      onUpdateSession((current) => ({
        ...current,
        rangePlacement: null,
        message: overlayT("placementCanceled"),
      }));
    }
    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [onUpdateSession, session.rangePlacement]);

  useEffect(() => {
    if (!session.rangeMeasurements.some((range) => range.showTooltip)) return;
    function handlePointerDown(event: PointerEvent) {
      const target = event.target as HTMLElement | null;
      if (
        target?.closest(
          ".rangeMeasurementTooltip, .rangeBand, .rangeMeasurementItem, .measurementAddPopover, .rangeMeasurementAddMenu, .rangeMeasurementSettingsMenu, .rangeItemMenu",
        )
      ) {
        return;
      }
      onUpdateSession((current) => ({
        ...current,
        rangeMeasurements: current.rangeMeasurements.map((range) => ({ ...range, showTooltip: false })),
      }));
    }
    document.addEventListener("pointerdown", handlePointerDown, true);
    return () => document.removeEventListener("pointerdown", handlePointerDown, true);
  }, [onUpdateSession, session.rangeMeasurements]);

  function sampleToPercent(sample: number) {
    const ratio = (sample - viewportStart) / Math.max(1, viewportSamples);
    return ratio * 100;
  }

  function clientXToSample(clientX: number, host: HTMLElement) {
    const rect = host.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return Math.max(0, Math.min(totalSamples, Math.round(viewportStart + ratio * viewportSamples)));
  }

  function pointerToPlacement(clientX: number, clientY: number, host: HTMLElement, fixedChannelIndex?: number) {
    const rect = host.getBoundingClientRect();
    const fixedRowIndex = fixedChannelIndex == null ? undefined : visibleChannelIndexes.indexOf(fixedChannelIndex);
    const resolved = resolveWaveformPointerSample({
      clientX,
      clientY,
      fixedChannelIndex: fixedRowIndex != null && fixedRowIndex >= 0 ? fixedRowIndex : undefined,
      rect,
      rowHeights,
      rowTopInsets,
      tile,
      totalSamples,
      viewportSamples,
      viewportStart,
    });
    const rowIndex = resolved.channelIndex;
    if (rowIndex === null) return null;
    const channelIndex = visibleChannelIndexes[rowIndex];
    if (channelIndex == null) return null;
    return {
      channelIndex,
      sourceChannel: tile?.channels[rowIndex]?.channel ?? channelIndex,
      rawSample: resolved.rawSample,
      sample: Math.round(resolved.sample),
    };
  }

  function requestRangePlacementSnap(
    clientX: number,
    clientY: number,
    host: HTMLElement,
    fixedChannelIndex?: number,
  ) {
    if (!snapToHost) return;
    const next = pointerToPlacement(clientX, clientY, host, fixedChannelIndex);
    if (!next) return;
    const requestId = rangeSnapRequestRef.current + 1;
    rangeSnapRequestRef.current = requestId;
    void nearestDigitalTransition(session.id, {
      channel: next.sourceChannel,
      sample: Math.round(next.rawSample),
    }).then((transition) => {
      if (!transition || requestId !== rangeSnapRequestRef.current) return;
      const samplesPerPixel = viewportSamples / Math.max(1, host.clientWidth);
      const withinThreshold = Math.abs(transition.sample - next.rawSample) <= samplesPerPixel * 8;
      const previousGap = transition.previous_sample == null
        ? 0
        : (transition.sample - transition.previous_sample) / samplesPerPixel;
      const nextGap = transition.next_sample == null
        ? Number.POSITIVE_INFINITY
        : (transition.next_sample - transition.sample) / samplesPerPixel;
      const pulseIsWideEnough = previousGap >= 8 || nextGap >= 8;
      if (!withinThreshold || !pulseIsWideEnough) return;
      onUpdateSession((current) => {
        const placement = current.rangePlacement;
        if (!placement) return current;
        return {
          ...current,
          rangePlacement: {
            ...placement,
            channelIndex: placement.startSample === null ? next.channelIndex : placement.channelIndex,
            currentSample: Math.round(transition.sample),
          },
        };
      });
    }).catch(() => {
      // Coarse tile data remains the immediate placement fallback.
    });
  }

  function selectRange(id: string, showTooltip = false) {
    onUpdateSession((current) => ({
      ...current,
      rangeMeasurements: current.rangeMeasurements.map((range) => ({
        ...range,
        selected: range.id === id,
        showTooltip: range.id === id ? showTooltip || range.showTooltip : false,
      })),
    }));
  }

  function updateDraggedRange(clientX: number, host: HTMLElement) {
    const drag = dragRef.current;
    if (!drag) return;
    const draggedRange = session.rangeMeasurements.find((range) => range.id === drag.id);
    if (!draggedRange) return;
    const hostRect = host.getBoundingClientRect();
    const sample = pointerToPlacement(
      clientX,
      hostRect.top + hostRect.height / 2,
      host,
      draggedRange.channelIndex,
    )?.sample ?? clientXToSample(clientX, host);
    onUpdateSession((current) => ({
      ...current,
      rangeMeasurements: current.rangeMeasurements.map((range) => {
        if (range.id !== drag.id) return range;
        if (drag.edge === "start") {
          if (sample > range.endSample) {
            dragRef.current = { ...drag, edge: "end" };
            return { ...range, startSample: range.endSample, endSample: sample, selected: true, showTooltip: true };
          }
          return { ...range, startSample: Math.max(0, Math.min(sample, range.endSample - 1)), selected: true, showTooltip: true };
        }
        if (sample < range.startSample) {
          dragRef.current = { ...drag, edge: "start" };
          return { ...range, startSample: sample, endSample: range.startSample, selected: true, showTooltip: true };
        }
        return { ...range, endSample: Math.min(totalSamples, Math.max(sample, range.startSample + 1)), selected: true, showTooltip: true };
      }),
    }));
  }

  function handlePointerDown(
    id: string,
    edge: "start" | "end",
    event: ReactPointerEvent<HTMLButtonElement>,
  ) {
    const host = event.currentTarget.closest(".rangeOverlay") as HTMLElement | null;
    if (!host) return;
    dragRef.current = { edge, id };
    event.currentTarget.setPointerCapture(event.pointerId);
    event.stopPropagation();
    selectRange(id, true);
    updateDraggedRange(event.clientX, host);
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLButtonElement>) {
    const host = event.currentTarget.closest(".rangeOverlay") as HTMLElement | null;
    if (!host || !dragRef.current) return;
    event.stopPropagation();
    updateDraggedRange(event.clientX, host);
  }

  function handlePointerUp(event: ReactPointerEvent<HTMLButtonElement>) {
    dragRef.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
    event.stopPropagation();
  }

  function updatePlacementHover(clientX: number, clientY: number, host: HTMLElement) {
    if (!session.rangePlacement) return;
    const next = pointerToPlacement(
      clientX,
      clientY,
      host,
      session.rangePlacement.startSample !== null ? session.rangePlacement.channelIndex ?? undefined : undefined,
    );
    onUpdateSession((current) => {
      if (!current.rangePlacement) return current;
      return {
        ...current,
        rangePlacement: {
          ...current.rangePlacement,
          channelIndex: next?.channelIndex ?? null,
          currentSample: next?.sample ?? null,
        },
      };
    });
    requestRangePlacementSnap(
      clientX,
      clientY,
      host,
      session.rangePlacement.startSample !== null ? session.rangePlacement.channelIndex ?? undefined : undefined,
    );
  }

  function finishPlacement(channelIndex: number, startSample: number, endSample: number) {
    onUpdateSession((current) => ({
      ...current,
      rangePlacement: null,
      rangeMeasurements: [
        ...current.rangeMeasurements.map((range) => ({ ...range, selected: false, showTooltip: false })),
        createRangeMeasurement(current, channelIndex, startSample, endSample),
      ],
      message: overlayT("rangeAdded"),
    }));
  }

  function handlePlacementPointerDown(event: PointerEvent, host: HTMLElement) {
    if (!session.rangePlacement || event.button !== 0) return;
    const next = pointerToPlacement(
      event.clientX,
      event.clientY,
      host,
      session.rangePlacement.startSample !== null ? session.rangePlacement.channelIndex ?? undefined : undefined,
    );
    if (!next) return;
    event.preventDefault();
    event.stopPropagation();

    if (session.rangePlacement.startSample !== null) {
      finishPlacement(session.rangePlacement.channelIndex ?? next.channelIndex, session.rangePlacement.startSample, next.sample);
      return;
    }

    placementDragRef.current = {
      channelIndex: next.channelIndex,
      pointerId: event.pointerId,
      startSample: next.sample,
      startX: event.clientX,
    };
    onUpdateSession((current) => ({
      ...current,
      rangePlacement: current.rangePlacement
        ? {
            ...current.rangePlacement,
            channelIndex: next.channelIndex,
            currentSample: next.sample,
            startSample: next.sample,
          }
        : current.rangePlacement,
    }));
  }

  function handlePlacementPointerUp(event: PointerEvent, host: HTMLElement) {
    if (!session.rangePlacement) return;
    const drag = placementDragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const next = pointerToPlacement(event.clientX, event.clientY, host, drag.channelIndex);
    placementDragRef.current = null;
    if (!next) return;
    const distance = Math.abs(event.clientX - drag.startX);
    if (distance > 2) {
      event.preventDefault();
      event.stopPropagation();
      finishPlacement(drag.channelIndex, drag.startSample, next.sample);
    }
  }

  useEffect(() => {
    if (!session.rangePlacement) {
      lastPlacementPointerRef.current = null;
      return;
    }
    const host = document.querySelector<HTMLElement>(".waveformCanvasHost");
    if (!host) return;
    const placementHost = host;
    function insideHost(clientX: number, clientY: number) {
      const rect = placementHost.getBoundingClientRect();
      return clientX >= rect.left && clientX <= rect.right && clientY >= rect.top && clientY <= rect.bottom;
    }
    function handleMove(event: PointerEvent) {
      lastPlacementPointerRef.current = { x: event.clientX, y: event.clientY };
      const hasStart = session.rangePlacement?.startSample !== null;
      if (hasStart || insideHost(event.clientX, event.clientY)) {
        updatePlacementHover(event.clientX, event.clientY, placementHost);
      }
    }
    function handleDown(event: PointerEvent) {
      if (event.button !== 0 || !insideHost(event.clientX, event.clientY)) return;
      lastPlacementPointerRef.current = { x: event.clientX, y: event.clientY };
      handlePlacementPointerDown(event, placementHost);
    }
    function handleUp(event: PointerEvent) {
      if (!placementDragRef.current) return;
      handlePlacementPointerUp(event, placementHost);
    }
    document.addEventListener("pointermove", handleMove, { passive: true });
    document.addEventListener("pointerdown", handleDown, true);
    document.addEventListener("pointerup", handleUp, true);
    document.addEventListener("pointercancel", handleUp, true);
    return () => {
      document.removeEventListener("pointermove", handleMove);
      document.removeEventListener("pointerdown", handleDown, true);
      document.removeEventListener("pointerup", handleUp, true);
      document.removeEventListener("pointercancel", handleUp, true);
    };
  }, [
    rowHeights,
    rowTopInsets,
    session.rangePlacement?.channelIndex,
    session.rangePlacement?.startSample,
    session.rangePlacement?.startedBy,
    viewportSamples,
    viewportStart,
    tile,
    totalSamples,
    visibleChannelIndexes,
  ]);

  useEffect(() => {
    if (!session.rangePlacement || !lastPlacementPointerRef.current) return;
    const host = document.querySelector<HTMLElement>(".waveformCanvasHost");
    if (!host) return;
    const { x, y } = lastPlacementPointerRef.current;
    updatePlacementHover(x, y, host);
  }, [viewportSamples, viewportStart, tile]);

  if (!session.summary || totalSamples <= 0 || (session.rangeMeasurements.length === 0 && !session.rangePlacement)) {
    return null;
  }

  function updateTooltipRange(id: string, patch: Partial<UiRangeMeasurement>) {
    onUpdateSession((current) => ({
      ...current,
      rangeMeasurements: current.rangeMeasurements.map((range) =>
        range.id === id ? { ...range, ...patch } : range,
      ),
    }));
  }

  function passWheelToWaveform(event: ReactWheelEvent<HTMLElement>) {
    const host = document.querySelector<HTMLElement>(".waveformCanvasHost");
    if (!host) return;
    event.preventDefault();
    event.stopPropagation();
    const source = event.nativeEvent;
    host.dispatchEvent(new WheelEvent("wheel", {
      altKey: source.altKey,
      bubbles: true,
      cancelable: true,
      clientX: source.clientX,
      clientY: source.clientY,
      ctrlKey: source.ctrlKey,
      deltaMode: source.deltaMode,
      deltaX: source.deltaX,
      deltaY: source.deltaY,
      deltaZ: source.deltaZ,
      metaKey: source.metaKey,
      shiftKey: source.shiftKey,
    }));
  }

  const placingPreview =
    session.rangePlacement?.channelIndex !== null &&
    session.rangePlacement?.currentSample !== null
      ? session.rangePlacement
      : null;

  return (
    <div
      className={`rangeOverlay ${session.rangePlacement ? "placing" : ""}`}
      aria-hidden="false"
    >
      {session.rangeMeasurements.map((range) => {
        const rowIndex = visibleChannelIndexes.indexOf(range.channelIndex);
        const row = rowIndex >= 0 ? rowLayout[rowIndex] : undefined;
        if (!row) return null;
        const startPct = sampleToPercent(range.startSample);
        const endPct = sampleToPercent(range.endSample);
        const left = Math.max(0, Math.min(100, startPct));
        const right = Math.max(0, Math.min(100, endPct));
        const width = Math.max(0, right - left);
        if (endPct <= 0 || startPct >= 100 || width <= 0) return null;
        return (
          <div
            className={`rangeBand ${range.selected ? "selected" : ""}`}
            key={range.id}
            onWheel={passWheelToWaveform}
            onPointerDown={(event) => {
              event.stopPropagation();
              selectRange(range.id, true);
            }}
            style={
              {
                height: row.height,
                left: `${left}%`,
                top: row.top,
                width: `${width}%`,
                "--range-color": range.color,
              } as CSSProperties
            }
          >
            <span className="rangeCenterFill" />
            {startPct >= 0 && startPct <= 100 && (
              <button
                aria-label={overlayT("rangeStartAria", { name: range.name })}
                className="rangeEdge start"
                onPointerDown={(event) => handlePointerDown(range.id, "start", event)}
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
                onPointerCancel={handlePointerUp}
                type="button"
              />
            )}
            {endPct >= 0 && endPct <= 100 && (
              <button
                aria-label={overlayT("rangeEndAria", { name: range.name })}
                className="rangeEdge end"
                onPointerDown={(event) => handlePointerDown(range.id, "end", event)}
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
                onPointerCancel={handlePointerUp}
                type="button"
              />
            )}
          </div>
        );
      })}
      {placingPreview && (
        <PlacingRangePreview
          placement={placingPreview}
          rowLayout={rowLayout}
          sampleToPercent={sampleToPercent}
          visibleChannelIndexes={visibleChannelIndexes}
        />
      )}
      {session.rangeMeasurements.map((range) => {
        if (!range.selected || !range.showTooltip) return null;
        const rowIndex = visibleChannelIndexes.indexOf(range.channelIndex);
        const row = rowIndex >= 0 ? rowLayout[rowIndex] : undefined;
        if (!row) return null;
        return (
          <RangeMeasurementTooltip
            key={`${range.id}-tooltip`}
            onDelete={() =>
              onUpdateSession((current) => ({
                ...current,
                rangeMeasurements: current.rangeMeasurements.filter((item) => item.id !== range.id),
              }))
            }
            onUpdate={(patch) => updateTooltipRange(range.id, patch)}
            onOpenExtensions={onOpenExtensions}
            range={range}
            sampleRateHz={session.summary?.metadata.sample_rate_hz ?? session.settings.sample_rate_hz}
            style={
              range.tooltipPosition
                ? ({
                    left: range.tooltipPosition.x,
                    top: range.tooltipPosition.y,
                    transform: "none",
                  } as CSSProperties)
                : ({
                    left: `clamp(236px, ${(sampleToPercent(range.startSample) + sampleToPercent(range.endSample)) / 2}%, calc(100% - 236px))`,
                    top: row.top + 10,
                  } as CSSProperties)
            }
          />
        );
      })}
    </div>
  );
}

function PlacingRangePreview({
  placement,
  rowLayout,
  sampleToPercent,
  visibleChannelIndexes,
}: {
  placement: UiRangePlacement;
  rowLayout: ReturnType<typeof getSaleaeGraphChannelLayout>;
  sampleToPercent: (sample: number) => number;
  visibleChannelIndexes: number[];
}) {
  if (placement.channelIndex === null || placement.currentSample === null) return null;
  const rowIndex = visibleChannelIndexes.indexOf(placement.channelIndex);
  const row = rowIndex >= 0 ? rowLayout[rowIndex] : undefined;
  if (!row) return null;
  const start = placement.startSample ?? placement.currentSample;
  const startPct = sampleToPercent(start);
  const endPct = sampleToPercent(placement.currentSample);
  if (placement.startSample === null) {
    if (startPct < 0 || startPct > 100) return null;
    return (
      <div
        className="placingRangeIndicator"
        style={
          {
            height: row.height,
            left: `${startPct}%`,
            top: row.top,
            "--range-color": RANGE_COLORS[0],
          } as CSSProperties
        }
      />
    );
  }
  const left = Math.max(0, Math.min(100, Math.min(startPct, endPct)));
  const right = Math.max(0, Math.min(100, Math.max(startPct, endPct)));
  const width = Math.max(0.25, right - left);
  return (
    <div
      className="placingRangeBand"
      style={
        {
          height: row.height,
          left: `${left}%`,
          top: row.top,
          width: `${width}%`,
          "--range-color": RANGE_COLORS[0],
        } as CSSProperties
      }
    >
      <span />
    </div>
  );
}

function RangeMeasurementTooltip({
  onDelete,
  onOpenExtensions,
  onUpdate,
  range,
  sampleRateHz,
  style,
}: {
  onDelete: () => void;
  onOpenExtensions: () => void;
  onUpdate: (patch: Partial<UiRangeMeasurement>) => void;
  range: UiRangeMeasurement;
  sampleRateHz: number;
  style: CSSProperties;
}) {
  const { t: overlayT } = useTranslation("overlays");
  const [addOpen, setAddOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const dragRef = useRef<{ offsetX: number; offsetY: number; pointerId: number } | null>(null);
  const tooltipRef = useRef<HTMLElement | null>(null);
  const measurementIds = ensureRangeMeasurementIds(range.measurements);
  const stats = range.measurementStats;
  const deltaSeconds = stats
    ? stats.duration_samples / Math.max(1, stats.sample_rate_hz || sampleRateHz)
    : null;
  const displayedMeasurements = measurementIds.flatMap((id) => {
    const definition = rangeMeasurementDefinition(id);
    if (!definition) return [];
    return [{ definition, formatted: formatRangeMeasurementValue(id, stats) }];
  });

  function copyRange() {
    void navigator.clipboard?.writeText(
      copyRangeMeasurementValues({
        channelIndex: range.channelIndex,
        measurementIds,
        name: range.name,
        note: range.note,
        stats,
      }),
    );
  }

  function boundedTooltipPosition(clientX: number, clientY: number, tooltip: HTMLElement) {
    const overlay = tooltip.closest(".rangeOverlay") as HTMLElement | null;
    const drag = dragRef.current;
    if (!overlay || !drag) return null;
    const overlayRect = overlay.getBoundingClientRect();
    const tooltipRect = tooltip.getBoundingClientRect();
    const maxX = Math.max(0, overlayRect.width - tooltipRect.width);
    const maxY = Math.max(0, overlayRect.height - tooltipRect.height);
    return {
      x: Math.max(0, Math.min(maxX, clientX - overlayRect.left - drag.offsetX)),
      y: Math.max(0, Math.min(maxY, clientY - overlayRect.top - drag.offsetY)),
    };
  }

  function isTooltipDragTargetBlocked(target: EventTarget | null) {
    return Boolean(
      (target as HTMLElement | null)?.closest(
        "button, input, textarea, .rangeMeasurementAddMenu, .rangeMeasurementSettingsMenu",
      ),
    );
  }

  function beginTooltipDrag(clientX: number, clientY: number, tooltip: HTMLElement, pointerId: number) {
    const tooltipRect = tooltip.getBoundingClientRect();
    dragRef.current = {
      offsetX: clientX - tooltipRect.left,
      offsetY: clientY - tooltipRect.top,
      pointerId,
    };
  }

  function handleDragPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (isTooltipDragTargetBlocked(event.target)) return;
    const tooltip = event.currentTarget.closest(".rangeMeasurementTooltip") as HTMLElement | null;
    const overlay = tooltip?.closest(".rangeOverlay") as HTMLElement | null;
    if (!tooltip || !overlay || event.button !== 0) return;
    beginTooltipDrag(event.clientX, event.clientY, tooltip, event.pointerId);
    event.currentTarget.setPointerCapture(event.pointerId);
    event.preventDefault();
    event.stopPropagation();
  }

  function handleDragMouseDown(event: ReactMouseEvent<HTMLDivElement>) {
    if (isTooltipDragTargetBlocked(event.target) || event.button !== 0) return;
    const tooltip = tooltipRef.current;
    if (!tooltip) return;
    beginTooltipDrag(event.clientX, event.clientY, tooltip, -1);
    const handleMouseMove = (moveEvent: MouseEvent) => {
      const position = boundedTooltipPosition(moveEvent.clientX, moveEvent.clientY, tooltip);
      if (position) onUpdate({ tooltipPosition: position });
      moveEvent.preventDefault();
    };
    const handleMouseUp = (upEvent: MouseEvent) => {
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
      dragRef.current = null;
      upEvent.preventDefault();
    };
    document.addEventListener("mousemove", handleMouseMove);
    document.addEventListener("mouseup", handleMouseUp);
    event.preventDefault();
    event.stopPropagation();
  }

  function handleDragPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const tooltip = event.currentTarget.closest(".rangeMeasurementTooltip") as HTMLElement | null;
    if (!tooltip) return;
    const position = boundedTooltipPosition(event.clientX, event.clientY, tooltip);
    if (position) onUpdate({ tooltipPosition: position });
    event.preventDefault();
    event.stopPropagation();
  }

  function handleDragPointerUp(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    event.preventDefault();
    event.stopPropagation();
  }

  return (
    <section
      ref={tooltipRef}
      className="rangeMeasurementTooltip"
      onPointerDown={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
      style={
        {
          ...style,
          "--range-color": range.color,
        } as CSSProperties
      }
    >
      <div className="rangeTooltipGrid">
        <RangeMetricCell
          fullValue={deltaSeconds == null ? overlayT("measurementPending") : `${deltaSeconds} s`}
          label={overlayT("deltaT")}
          labelHtml="&Delta;T"
          value={formatDeltaTime(stats, sampleRateHz)}
        />
        {displayedMeasurements.map(({ definition, formatted }) => (
          <RangeMetricCell
            fullValue={formatted.fullValue}
            key={definition.id}
            label={definition.label}
            labelHtml={definition.labelHtml}
            value={range.measurementStatsBusy && !stats ? "..." : formatted.value}
          />
        ))}
      </div>
      {range.measurementError && <div className="rangeMeasurementError">{range.measurementError}</div>}
      <div
        className="rangeTooltipDragBar"
        onMouseDown={handleDragMouseDown}
        onPointerDown={handleDragPointerDown}
        onPointerMove={handleDragPointerMove}
        onPointerUp={handleDragPointerUp}
        onPointerCancel={handleDragPointerUp}
        title={overlayT("dragToMove")}
      >
        <div className="rangeTooltipPopoverHost">
          <button
            className={`rangeTooltipIconButton ${addOpen ? "selected" : ""}`}
            onClick={() => {
              setSettingsOpen(false);
              setAddOpen((open) => !open);
            }}
            title={overlayT("addOrRemoveMeasurements")}
            type="button"
          >
            <SaleaeIcon name="plus" size={12} />
          </button>
          {addOpen && (
            <RangeMeasurementAddMenu
              measurementIds={measurementIds}
              onChange={(measurements) => onUpdate({ measurements })}
              onOpenExtensions={onOpenExtensions}
            />
          )}
        </div>
        <div className="rangeTooltipPopoverHost">
          <button
            className={`rangeTooltipIconButton ${settingsOpen ? "selected" : ""}`}
            onClick={() => {
              setAddOpen(false);
              setSettingsOpen((open) => !open);
            }}
            title={overlayT("annotationSetting")}
            type="button"
          >
            <SaleaeIcon name="gear" size={13} />
          </button>
          {settingsOpen && (
            <RangeMeasurementSettingsMenu
              annotationsVisible={range.annotationsVisible}
              onChange={(annotationsVisible) => onUpdate({ annotationsVisible })}
            />
          )}
        </div>
        <button className="rangeTooltipIconButton" onClick={copyRange} title={overlayT("copy")} type="button">
          <SaleaeIcon name="copy" size={13} />
        </button>
      </div>
      <div className="rangeTooltipCommentBox">
        <textarea
          onChange={(event) => onUpdate({ note: event.target.value })}
          placeholder={overlayT("commentPlaceholder")}
          rows={1}
          value={range.note}
        />
        <div className="rangeTooltipLowerPart">
          <div className="rangeTooltipColorGrid">
            {RANGE_COLORS.map((color) => (
              <button
                aria-label={overlayT("useColor", { color })}
                className={color === range.color ? "selected" : ""}
                key={color}
                onClick={() => onUpdate({ color })}
                style={{ "--range-color": color } as CSSProperties}
                type="button"
              >
                {color === range.color ? <SaleaeIcon name="checkmark" size={10} /> : null}
              </button>
            ))}
          </div>
          <button className="rangeTooltipIconButton" onClick={onDelete} title={overlayT("delete")} type="button">
            <SaleaeIcon name="trash" size={14} />
          </button>
        </div>
      </div>
    </section>
  );
}

function RangeMetricCell({
  fullValue,
  label,
  labelHtml,
  value,
}: {
  fullValue: string;
  label: string;
  labelHtml: string;
  value: string;
}) {
  return (
    <div className="rangeMetricCell">
      <span aria-label={label} dangerouslySetInnerHTML={{ __html: labelHtml }} title={label} />
      <strong title={fullValue}>{value}</strong>
    </div>
  );
}

function RangeMeasurementAddMenu({
  measurementIds,
  onChange,
  onOpenExtensions,
}: {
  measurementIds: DigitalRangeMeasurementId[];
  onChange: (measurementIds: DigitalRangeMeasurementId[]) => void;
  onOpenExtensions: () => void;
}) {
  const { t: overlayT } = useTranslation("overlays");
  const [search, setSearch] = useState("");
  const selected = new Set(measurementIds);
  const filteredCategories = DIGITAL_RANGE_MEASUREMENT_CATEGORIES.map((category) => ({
    ...category,
    measurements: category.measurements.filter((measurement) => {
      const query = search.trim().toLowerCase();
      if (!query) return true;
      return (
        measurement.label.toLowerCase().includes(query) ||
        measurement.description.toLowerCase().includes(query)
      );
    }),
  })).filter((category) => category.measurements.length > 0);

  function toggle(id: DigitalRangeMeasurementId) {
    if (selected.has(id)) {
      onChange(measurementIds.filter((measurementId) => measurementId !== id));
      return;
    }
    onChange([...measurementIds, id]);
  }

  return (
    <div className="rangeMeasurementAddMenu" onClick={(event) => event.stopPropagation()}>
      <div className="rangeMeasurementAddSearch">
        <Search size={13} />
        <input
          autoFocus
          onChange={(event) => setSearch(event.target.value)}
          placeholder={overlayT("searchEllipsis")}
          value={search}
        />
      </div>
      <div className="rangeMeasurementAddActions">
        <button onClick={() => onChange([...DEFAULT_DIGITAL_RANGE_MEASUREMENTS])} type="button">
          {overlayT("all")}
        </button>
        <button onClick={() => onChange([])} type="button">
          {overlayT("clear")}
        </button>
      </div>
      <div className="rangeMeasurementAddList">
        {filteredCategories.map((category) => (
          <section key={category.name}>
            <strong>{category.name}</strong>
            {category.measurements.map((measurement) => {
              const enabled = selected.has(measurement.id);
              return (
                <button
                  className={enabled ? "enabled" : ""}
                  key={measurement.id}
                  onClick={() => toggle(measurement.id)}
                  title={measurement.description}
                  type="button"
                >
                  <span
                    aria-label={measurement.label}
                    dangerouslySetInnerHTML={{ __html: measurement.labelHtml }}
                    title={measurement.label}
                  />
                  <span className="rangeMeasurementAddToggle">
                    <SaleaeIcon name={enabled ? "minus" : "plus"} size={8} />
                  </span>
                </button>
              );
            })}
          </section>
        ))}
      </div>
      <button className="rangeMeasurementMoreButton" onClick={onOpenExtensions} type="button">
        <SaleaeSidebarIcon iconUrl={extensionsIcon} />
        {overlayT("installMoreMeasurements")}
      </button>
    </div>
  );
}

function RangeMeasurementSettingsMenu({
  annotationsVisible,
  onChange,
}: {
  annotationsVisible: boolean;
  onChange: (annotationsVisible: boolean) => void;
}) {
  const { t: overlayT } = useTranslation("overlays");
  return (
    <div className="rangeMeasurementSettingsMenu" onClick={(event) => event.stopPropagation()}>
      <label>
        <span>{overlayT("displayAnnotations")}</span>
        <span className={`saleaeSwitch ${annotationsVisible ? "checked" : ""}`}>
          <input
            checked={annotationsVisible}
            onChange={(event) => onChange(event.target.checked)}
            type="checkbox"
          />
          <span className="saleaeSwitchTrack">
            <span className="saleaeSwitchIcon checkedIcon">
              <SaleaeIcon name="checkmark" size={8} />
            </span>
            <span className="saleaeSwitchIcon uncheckedIcon">
              <SaleaeIcon name="cross" size={8} />
            </span>
            <span className="saleaeSwitchHandle" />
          </span>
        </span>
      </label>
    </div>
  );
}

function LegacyTimingMarkersOverlay({
  onUpdateSession,
  session,
}: {
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  session: UiSession;
}) {
  const dragRef = useRef<{ edge: "end" | "start"; id: string } | null>(null);
  const totalSamples = session.summary?.metadata.sample_count ?? 0;
  if (!session.summary || totalSamples <= 0 || session.timingMarkers.length === 0) return null;

  function sampleToPercent(sample: number) {
    const ratio = (sample - session.viewportStart) / Math.max(1, session.viewportSamples);
    return Math.max(0, Math.min(1, ratio)) * 100;
  }

  function clientXToSample(clientX: number, host: HTMLElement) {
    const rect = host.getBoundingClientRect();
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)));
    return Math.max(0, Math.min(totalSamples, Math.round(session.viewportStart + ratio * session.viewportSamples)));
  }

  function selectMarker(id: string) {
    onUpdateSession((current) => ({
      ...current,
      timingMarkers: current.timingMarkers.map((marker) => ({ ...marker, selected: marker.id === id })),
    }));
  }

  function updateDraggedMarker(clientX: number, host: HTMLElement) {
    const drag = dragRef.current;
    if (!drag) return;
    const sample = clientXToSample(clientX, host);
    onUpdateSession((current) => ({
      ...current,
      timingMarkers: current.timingMarkers.map((marker) => {
        if (marker.id !== drag.id) return marker;
        if (marker.type === "single" || drag.edge === "start") {
          return {
            ...marker,
            sample: marker.type === "pair" ? Math.min(sample, (marker.endSample ?? sample + 1) - 1) : sample,
            selected: true,
          };
        }
        return { ...marker, endSample: Math.max(sample, marker.sample + 1), selected: true };
      }),
    }));
  }

  function handlePointerDown(
    id: string,
    edge: "end" | "start",
    event: ReactPointerEvent<HTMLButtonElement>,
  ) {
    const host = event.currentTarget.parentElement?.parentElement;
    if (!host) return;
    dragRef.current = { edge, id };
    event.currentTarget.setPointerCapture(event.pointerId);
    event.stopPropagation();
    selectMarker(id);
    updateDraggedMarker(event.clientX, host);
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLButtonElement>) {
    const host = event.currentTarget.parentElement?.parentElement;
    if (!host || !dragRef.current) return;
    event.stopPropagation();
    updateDraggedMarker(event.clientX, host);
  }

  function handlePointerUp(event: ReactPointerEvent<HTMLButtonElement>) {
    dragRef.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
    event.stopPropagation();
  }

  return (
    <div className="timingMarkerOverlay" aria-hidden="false">
      {session.timingMarkers.map((marker) => {
        const start = sampleToPercent(marker.sample);
        const end = sampleToPercent(marker.endSample ?? marker.sample);
        const width = Math.max(0, end - start);
        return (
          <div
            className={`timingMarkerBand ${marker.type} ${marker.selected ? "selected" : ""}`}
            key={marker.id}
            onPointerDown={(event) => {
              event.stopPropagation();
              selectMarker(marker.id);
            }}
            style={{ left: `${start}%`, width: `${marker.type === "pair" ? width : 0}%` }}
          >
            <button
              aria-label={`${marker.label} start`}
              className="timingMarkerLine start"
              onPointerDown={(event) => handlePointerDown(marker.id, "start", event)}
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onPointerCancel={handlePointerUp}
              type="button"
            >
              <span>{marker.type === "pair" ? "A1" : "T"}</span>
            </button>
            {marker.type === "pair" && (
              <button
                aria-label={`${marker.label} end`}
                className="timingMarkerLine end"
                onPointerDown={(event) => handlePointerDown(marker.id, "end", event)}
                onPointerMove={handlePointerMove}
                onPointerUp={handlePointerUp}
                onPointerCancel={handlePointerUp}
                type="button"
              >
                <span>A2</span>
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}

function BottomBar({
  activeSessionId,
  devices,
  remoteHosts = [],
  onOpenRemoteConnect,
  remote,
  editDisabledReason,
  footerPopover,
  onChangeLocale,
  onCloseSession,
  onCreateSession,
  onDuplicateSession,
  onRefreshDevices,
  onRenameSession,
  onSelectDevice,
  onSelectSession,
  onSetFooterPopover,
  onZoomFit,
  onZoomIn,
  onZoomOut,
  progressPercent,
  refElement,
  selectedDevice,
  selectedDeviceReady,
  sessions,
  status,
  summary,
  zoomLabel,
}: {
  activeSessionId: string | null;
  devices: DeviceInfo[];
  remoteHosts?: Array<ConnectedDesktopRemoteSummary & { devices: DeviceInfo[] }>;
  onOpenRemoteConnect?: () => void;
  remote?: boolean;
  editDisabledReason?: string;
  footerPopover: FooterPopover;
  onChangeLocale: (locale: AppLocale) => void;
  onCloseSession: (sessionId: string) => void;
  onCreateSession: (deviceId?: string) => void;
  onDuplicateSession: (sessionId: string) => void;
  onRefreshDevices: () => void;
  onRenameSession: (sessionId: string, name: string) => void;
  onSelectDevice: (deviceId: string) => void;
  onSelectSession: (sessionId: string) => void;
  onSetFooterPopover: (popover: FooterPopover) => void;
  onZoomFit: () => void;
  onZoomIn: () => void;
  onZoomOut: () => void;
  progressPercent: number;
  refElement: RefObject<HTMLElement>;
  selectedDevice: string;
  selectedDeviceReady: boolean;
  sessions: UiSession[];
  status: string;
  summary: CaptureSummary | null;
  zoomLabel: string;
}) {
  const { i18n, t } = useTranslation("footer");
  const physicalCount = devices.filter((device) => device.kind === "Usb").length;
  const deviceButtonText =
    physicalCount > 0 ? t("deviceCount", { count: physicalCount }) : t("disconnected");

  return (
    <footer className="bottomBar saleaeBottomBar" ref={refElement}>
      <div className="footerDeviceMenu">
        <FooterButton selected={footerPopover === "devices"} onClick={() => onSetFooterPopover(footerPopover === "devices" ? null : "devices")}>
          <Usb size={14} />
          <span>{deviceButtonText}</span>
        </FooterButton>
        {footerPopover === "devices" && (
          <FooterPopoverBox className="deviceMenuPopover" align="left">
            <div className="footerMenuHeading">
              {physicalCount > 0 ? t("connectedDevices") : t("demoDevices")}
            </div>
            <DeviceMenuRows
              devices={devices}
              onCreateSession={onCreateSession}
              onRefreshDevices={onRefreshDevices}
              onSelectDevice={onSelectDevice}
              selectedDevice={selectedDevice}
            />
          </FooterPopoverBox>
        )}
      </div>

      <div className="sessionTabs" role="tablist" aria-label={t("captureSessions")}>
        {sessions.map((session) => {
          const tabRemote = !remote ? remoteRuntimeForSession(session.id) : null;
          const isRemoteTab = Boolean(remote || tabRemote);
          return (
            <SessionTab
              isActive={session.id === activeSessionId}
              canRename={isRemoteTab ? !editDisabledReason : !session.readOnly}
              lockReason={isRemoteTab ? i18n.t("remote:captureLocked") : undefined}
              remoteHostLabel={tabRemote?.hostLabel ?? undefined}
              key={session.id}
              onClose={() => onCloseSession(session.id)}
              onDuplicate={() => onDuplicateSession(session.id)}
              onRename={(name) => onRenameSession(session.id, name)}
              onSelect={() => onSelectSession(session.id)}
              session={session}
            />
          );
        })}
      </div>

      {sessions.length > 0 && (
        <div className="newSessionMenu">
          <button
            className={`newSessionButton ${footerPopover === "newSession" ? "selected" : ""}`}
            title={t("newSession")}
            onClick={() => onSetFooterPopover(footerPopover === "newSession" ? null : "newSession")}
            type="button"
          >
            <Plus size={14} />
          </button>
          {footerPopover === "newSession" && (
            <FooterPopoverBox className="deviceMenuPopover newSessionPopover" align="left">
              <div className="footerMenuHeading">
                {remoteHosts.length > 0 ? i18n.t("remote:clientLocalDevicesGroup") : "New Session"}
              </div>
              <DeviceMenuRows
                devices={devices}
                onCreateSession={onCreateSession}
                onRefreshDevices={onRefreshDevices}
                selectedDevice={selectedDevice}
              />
              {remoteHosts.map((host) => (
                <Fragment key={host.hostId}>
                  <div className="footerMenuDivider" />
                  <div className="footerMenuHeading remoteFooterMenuHeading">
                    <span className={`remoteStatusDot ${host.online ? "online" : "offline"}`} />
                    <Globe size={12} />
                    <span>{i18n.t("remote:clientRemoteDevicesGroup", { host: host.hostLabel })}</span>
                  </div>
                  {host.devices.length === 0 ? (
                    <div className="footerMenuEmpty">{i18n.t("remote:clientNoRemoteDevices")}</div>
                  ) : (
                    host.devices.map((device) => (
                      <button
                        className={`footerMenuItem ${device.id === selectedDevice ? "selected" : ""}`}
                        disabled={!host.online}
                        key={device.id}
                        onClick={() => onCreateSession(device.id)}
                        type="button"
                      >
                        <Globe size={13} />
                        <span>{device.label}</span>
                      </button>
                    ))
                  )}
                </Fragment>
              ))}
              {onOpenRemoteConnect && (
                <>
                  <div className="footerMenuDivider" />
                  <button
                    className="footerMenuItem"
                    onClick={onOpenRemoteConnect}
                    type="button"
                  >
                    <PlugZap size={13} />
                    <span>{i18n.t("remote:clientNewRemoteSession")}</span>
                  </button>
                </>
              )}
            </FooterPopoverBox>
          )}
        </div>
      )}

      <div className="bottomStatus">
        <div className="capture-progress">
          <div className="progress-track">
            <div className="progress-fill" style={{ width: `${progressPercent}%` }} />
          </div>
          <span>{status}</span>
        </div>
        <span>{summary ? formatSamples(summary.metadata.sample_count) : t("noSamples")}</span>
        <span>{summary ? formatBytes(summary.bytes) : "0 B"}</span>
        <span>{selectedDeviceReady ? t("deviceReady") : t("noDevice")}</span>
      </div>

      <div className="zoomFooterMenu">
        <FooterButton selected={footerPopover === "zoom"} disabled={!summary} onClick={() => onSetFooterPopover(footerPopover === "zoom" ? null : "zoom")}>
          <span>{zoomLabel}</span>
        </FooterButton>
        {footerPopover === "zoom" && (
          <FooterPopoverBox className="zoomMenuPopover" align="right">
            <button className="footerMenuItem" onClick={onZoomIn} type="button">
              <ZoomIn size={14} />
              {t("zoomIn")}
            </button>
            <button className="footerMenuItem" onClick={onZoomOut} type="button">
              <ZoomOut size={14} />
              {t("zoomOut")}
            </button>
            <button className="footerMenuItem" onClick={onZoomFit} type="button">
              <Maximize2 size={14} />
              {t("zoomFit")}
            </button>
          </FooterPopoverBox>
        )}
      </div>

      <div className="zoomFooterMenu">
        <FooterButton
          selected={footerPopover === "language"}
          onClick={() => onSetFooterPopover(footerPopover === "language" ? null : "language")}
        >
          <Languages size={14} />
          <span>{i18n.resolvedLanguage === "zh-CN" ? "简体中文" : "English"}</span>
        </FooterButton>
        {footerPopover === "language" && (
          <FooterPopoverBox align="right" className="zoomMenuPopover">
            <div className="footerMenuHeading">{t("language")}</div>
            {SUPPORTED_LOCALES.map((locale) => (
              <button
                aria-pressed={i18n.resolvedLanguage === locale}
                className="footerMenuItem"
                key={locale}
                onClick={() => {
                  void i18n.changeLanguage(locale);
                  onChangeLocale(locale);
                }}
                type="button"
              >
                {locale === "zh-CN" ? "简体中文" : "English"}
              </button>
            ))}
          </FooterPopoverBox>
        )}
      </div>
    </footer>
  );
}

function SessionTab({
  isActive,
  canRename,
  lockReason,
  remoteHostLabel,
  onClose,
  onDuplicate,
  onRename,
  onSelect,
  session,
}: {
  isActive: boolean;
  canRename: boolean;
  lockReason?: string;
  remoteHostLabel?: string;
  onClose: () => void;
  onDuplicate: () => void;
  onRename: (name: string) => void;
  onSelect: () => void;
  session: UiSession;
}) {
  const { t } = useTranslation();
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number } | null>(null);

  useEffect(() => {
    if (!contextMenu) return;
    const close = () => setContextMenu(null);
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("pointerdown", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [contextMenu]);

  return (
    <div
      className={`sessionTab ${isActive ? "active" : ""}`}
      role="tab"
      aria-selected={isActive}
      onClick={onSelect}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onSelect();
        setContextMenu({ x: event.clientX, y: event.clientY });
      }}
    >
      {remoteHostLabel && (
        <span
          className="sessionTabRemoteIcon"
          title={i18n.t("remote:clientRemoteBadge", { host: remoteHostLabel })}
        >
          <Globe size={12} />
        </span>
      )}
      {isActive && canRename ? (
        <input
          aria-label={t("sessionName")}
          maxLength={128}
          value={session.name}
          onChange={(event) => onRename(event.target.value)}
          onClick={(event) => event.stopPropagation()}
        />
      ) : (
        <span>{session.name}</span>
      )}
      {session.readOnly && (
        <ReadOnlyLockIcon reason={lockReason} />
      )}
      <button
        aria-label={t("closeSession", { name: session.name })}
        disabled={session.busy}
        onClick={(event) => {
          event.stopPropagation();
          onClose();
        }}
        title={session.busy ? t("closeTabBusy") : t("closeTab")}
        type="button"
      >
        <X size={12} />
      </button>
      {isActive && <div className="sessionTabLine" />}
      {contextMenu && createPortal(
        <div
          className="sessionTabContextMenu saleaeContextMenu"
          onContextMenu={(event) => event.preventDefault()}
          onPointerDown={(event) => event.stopPropagation()}
          role="menu"
          style={{ left: contextMenu.x, top: contextMenu.y }}
        >
          <button
            disabled={session.busy}
            onClick={() => {
              setContextMenu(null);
              onDuplicate();
            }}
            role="menuitem"
            type="button"
          >
            <Copy size={13} />
            <span>{t("duplicateSessionSetup")}</span>
          </button>
        </div>,
        document.body,
      )}
    </div>
  );
}

function ReadOnlyLockIcon({ reason }: { reason?: string }) {
  const { t } = useTranslation();
  return (
    <svg
      aria-label={reason ?? t("readOnlySession")}
      className="sessionTabLock"
      width="10"
      height="14"
      viewBox="0 0 10 14"
      fill="none"
      role="img"
    >
      <path
        d="M3.009 6.409h5.496a.952.952 0 0 1 .952.955v5.684a.952.952 0 0 1-.952.952H.955A.955.955 0 0 1 0 13.048V7.364a.955.955 0 0 1 .955-.955h2.054Z"
        fill="currentColor"
        opacity="0.61"
      />
      <path
        d="M1.073 3.834V6.41h1.784V3.834c0-.524.2-1.026.555-1.396a1.86 1.86 0 0 1 2.679 0c.355.37.554.872.554 1.396V6.41H8.43V3.834C8.43 1.716 6.783 0 4.751 0 2.72 0 1.073 1.716 1.073 3.834Z"
        fill="currentColor"
        opacity="0.61"
      />
    </svg>
  );
}

function FooterButton({
  children,
  disabled = false,
  onClick,
  selected = false,
}: {
  children: ReactNode;
  disabled?: boolean;
  onClick: () => void;
  selected?: boolean;
}) {
  return (
    <button className={`footerButton ${selected ? "selected" : ""}`} disabled={disabled} onClick={onClick} type="button">
      <span className="footerButtonContent">{children}</span>
      {selected ? <ChevronUp size={11} /> : <ChevronDown size={11} />}
    </button>
  );
}

function FooterPopoverBox({
  align,
  children,
  className = "",
}: {
  align: "left" | "right";
  children: ReactNode;
  className?: string;
}) {
  return <div className={`footerPopover ${align === "right" ? "right" : "left"} ${className}`}>{children}</div>;
}

function DeviceMenuRows({
  devices,
  onCreateSession,
  onRefreshDevices,
  onSelectDevice,
  selectedDevice,
}: {
  devices: DeviceInfo[];
  onCreateSession: (deviceId?: string) => void;
  onRefreshDevices: () => void;
  onSelectDevice?: (deviceId: string) => void;
  selectedDevice: string;
}) {
  const { t } = useTranslation("footer");

  return (
    <div className="deviceMenuRows">
      {devices.map((device) => (
        <button
          className={`deviceMenuRow ${device.id === selectedDevice ? "selected" : ""}`}
          key={device.id}
          onClick={() => {
            onSelectDevice?.(device.id);
            onCreateSession(device.id);
          }}
          type="button"
        >
          <Usb size={15} />
          <span>{device.label}</span>
          <small>{device.kind === "Usb" ? "Connected" : "Demo"}</small>
        </button>
      ))}
      <button className="deviceMenuRow" onClick={onRefreshDevices} type="button">
        <RefreshCw size={15} />
        <span>{t("refreshDevices")}</span>
        <small>{t("scan")}</small>
      </button>
    </div>
  );
}

interface SidebarHostTools {
  extensions: UiExtensionRecord[];
  logStatus: LogStatus | null;
  onChangeExtensions: (updater: (extensions: UiExtensionRecord[]) => UiExtensionRecord[]) => void;
  onClearLogs: () => void | Promise<void>;
  onCopyLogFiles: () => void | Promise<void>;
  onCopyLogs: () => void | Promise<void>;
  onSaveLogs: () => void | Promise<void>;
  onNotify: (message: string) => void;
  desktopRemoteClient?: {
    initialTab: "host" | "connect";
    connectedHosts: ConnectedDesktopRemoteSummary[];
    onConnectedInWindow: (runtime: RemoteRuntime) => void;
    onDisconnectHost: (hostId: string) => void;
  };
}

interface RemoteAnalyzerData {
  key: string;
  addDisabledReason?: string;
  unavailableReason?: string;
  errors: ReadonlyMap<string, string>;
  readWindow: (analyzers: UiAnalyzerInstance[], query: string, start: number, end: number) => Promise<AnalyzerFrameTableWindow>;
}

interface RemoteSidebarOptions {
  captureDisabledReason?: string;
  editDisabledReason?: string;
}

export function RightSidebar({
  availableAnalyzers,
  devices,
  hostTools,
  standaloneRemote = false,
  remote,
  onChangePreferences,
  onAddAnalyzer,
  onAddRangeMeasurement,
  onAddMarkerPair,
  onAddSingleMarker,
  onChangeTimingMarkers,
  onUndoAnnotations,
  onDecodeAnalyzer,
  onEditAnalyzer,
  onGoToAnalyzerFrame,
  onOpenPreferences,
  onRefreshDevices,
  onSelectDevice,
  onSelectPanel,
  onSidebarPanelWidthChange,
  onUpdateSession,
  onUpdateSettings,
  onViewportChange,
  preferences,
  selectedDevice,
  selectedCapabilities,
  selectedPanel,
  sidebarPanelWidth,
  session,
}: {
  availableAnalyzers: AnalyzerLibraryChoice[];
  devices: DeviceInfo[];
  hostTools?: SidebarHostTools;
  standaloneRemote?: boolean;
  remote?: RemoteSidebarOptions;
  onChangePreferences: (updater: (current: UiPreferences) => UiPreferences) => void;
  onAddAnalyzer: (choiceOrName: AnalyzerLibraryChoice | string, backend?: DecoderBackendKind) => void;
  onAddRangeMeasurement: () => void;
  onAddMarkerPair: () => void;
  onAddSingleMarker: () => void;
  onChangeTimingMarkers: (updater: (markers: UiTimingMarker[]) => UiTimingMarker[], token?: string) => void;
  onUndoAnnotations: () => void;
  onDecodeAnalyzer: (analyzerId: string) => void;
  onEditAnalyzer: (analyzerId: string) => void;
  onGoToAnalyzerFrame: (analyzerId: string, frameIndex: number, zoom: boolean, frame?: DecodedFrame) => void;
  onOpenPreferences: () => void;
  onRefreshDevices: () => void;
  onSelectDevice: (deviceId: string) => void;
  onSelectPanel: (panel: SidebarPanel | undefined) => void;
  onSidebarPanelWidthChange: (width: number) => void;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  onUpdateSettings: (patch: Partial<CaptureSettings>) => void;
  onViewportChange: (start: number, samples: number) => void;
  preferences: UiPreferences;
  selectedDevice: string;
  selectedCapabilities: HardwareCaptureCapabilities | null;
  selectedPanel: SidebarPanel | undefined;
  sidebarPanelWidth: number;
  session: UiSession | null;
}) {
  const { t: panelsT } = useTranslation("panels");
  const { t: settingsT } = useTranslation("settings");
  const isStandaloneRemote = Boolean(standaloneRemote || currentRemoteRuntime());
  const panelOptions = { showAdvanced: preferences.showAdvancedPanel, remote: isStandaloneRemote };
  const activePanel = isStandaloneRemote && selectedPanel && !getSidebarPanelAllowed(selectedPanel, session, panelOptions).isSelectable ? undefined : selectedPanel;
  const resizeHandleRef = useRef<HTMLDivElement | null>(null);
  const resizeDragRef = useRef<{ pointerId: number; startX: number; startWidth: number } | null>(null);
  const resizeListenersCleanupRef = useRef<(() => void) | null>(null);

  function stopResize() {
    resizeListenersCleanupRef.current?.();
    resizeListenersCleanupRef.current = null;
    const drag = resizeDragRef.current;
    const handle = resizeHandleRef.current;
    if (drag && handle?.hasPointerCapture(drag.pointerId)) {
      handle.releasePointerCapture(drag.pointerId);
    }
    resizeDragRef.current = null;
    document.body.classList.remove("sidebar-resizing");
  }

  useEffect(() => stopResize, []);

  function handleResizePointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (!selectedPanel || event.button !== 0) return;
    const handle = resizeHandleRef.current;
    if (!handle) return;
    event.preventDefault();
    event.stopPropagation();
    resizeListenersCleanupRef.current?.();
    handle.setPointerCapture(event.pointerId);
    resizeDragRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth: sidebarPanelWidth,
    };
    document.body.classList.add("sidebar-resizing");

    const handlePointerMove = (nativeEvent: PointerEvent) => {
      const drag = resizeDragRef.current;
      if (!drag || nativeEvent.pointerId !== drag.pointerId) return;
      onSidebarPanelWidthChange(drag.startWidth + (drag.startX - nativeEvent.clientX));
    };

    const handlePointerUp = (nativeEvent: PointerEvent) => {
      const drag = resizeDragRef.current;
      if (!drag || nativeEvent.pointerId !== drag.pointerId) return;
      stopResize();
    };

    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", handlePointerUp);
    window.addEventListener("pointercancel", handlePointerUp);
    resizeListenersCleanupRef.current = () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", handlePointerUp);
      window.removeEventListener("pointercancel", handlePointerUp);
    };
  }

  return (
    <aside
      className="saleaeSidebarRoot"
      style={{ "--sidebar-panel-width": `${sidebarPanelWidth}px` } as CSSProperties}
    >
      {activePanel && (
        <section className="sidebarActiveComponent">
          <div
            ref={resizeHandleRef}
            aria-label={panelsT("resizeSidebar")}
            className="sidebarResizeHandle"
            onPointerDown={handleResizePointerDown}
            role="separator"
          />
          <SidebarPanelContent
            availableAnalyzers={availableAnalyzers}
            devices={devices}
            hostTools={hostTools}
            standaloneRemote={isStandaloneRemote}
            remote={remote}
            onChangePreferences={onChangePreferences}
            onAddAnalyzer={onAddAnalyzer}
            onAddRangeMeasurement={onAddRangeMeasurement}
            onAddMarkerPair={onAddMarkerPair}
            onAddSingleMarker={onAddSingleMarker}
            onChangeTimingMarkers={onChangeTimingMarkers}
            onUndoAnnotations={onUndoAnnotations}
            onDecodeAnalyzer={onDecodeAnalyzer}
            onEditAnalyzer={onEditAnalyzer}
            onGoToAnalyzerFrame={onGoToAnalyzerFrame}
            onRefreshDevices={onRefreshDevices}
            onSelectDevice={onSelectDevice}
            onSelectPanel={onSelectPanel}
            onUpdateSession={onUpdateSession}
            onUpdateSettings={onUpdateSettings}
            onViewportChange={onViewportChange}
            panel={activePanel}
            preferences={preferences}
            selectedCapabilities={selectedCapabilities}
            selectedDevice={selectedDevice}
            session={session}
          />
        </section>
      )}
      <nav className="panelSwitcher" aria-label={panelsT("sidebarPanels")}>
        <div className="panelSwitcherTopSection">
          {SIDEBAR_PANELS.map((panel) => {
            const meta = panelMeta[panel];
            const allowed = getSidebarPanelAllowed(panel, session, panelOptions);
            if (!allowed.isVisible) return null;
            const isSelected = activePanel === panel;
            const shortcut = SIDEBAR_PANEL_SHORTCUTS[panel];
            const label = panelsT(meta.labelKey);
            const title = shortcut ? `${label} (${shortcut})` : label;
            return (
              <WorkbenchRailButton
                key={panel}
                title={title}
                tooltip={allowed.disabledReasonKey ? panelsT(allowed.disabledReasonKey) : undefined}
                selected={isSelected}
                selectable={allowed.isSelectable}
                onClick={() => onSelectPanel(isSelected ? undefined : panel)}
              >
                <SaleaeSidebarIcon iconUrl={meta.iconUrl} />
                {panel === "measurements" && session?.rangeMeasurements.length ? <span className="indicatorDot" /> : null}
              </WorkbenchRailButton>
            );
          })}
        </div>
        <button
          aria-label={settingsT("preferences")}
          className="singleSwitcher selectableSwitcher preferencesSwitcher"
          data-help-tooltip={settingsT("preferences")}
          data-help-tooltip-at="left"
          data-testid="sidebar-preferences"
          onClick={onOpenPreferences}
          type="button"
        >
          <Settings2 aria-hidden size={20} />
        </button>
      </nav>
    </aside>
  );
}

function SidebarPanelContent({
  availableAnalyzers,
  devices,
  hostTools,
  standaloneRemote = false,
  remote,
  onChangePreferences,
  onAddAnalyzer,
  onAddRangeMeasurement,
  onAddMarkerPair,
  onAddSingleMarker,
  onChangeTimingMarkers,
  onUndoAnnotations,
  onDecodeAnalyzer,
  onEditAnalyzer,
  onGoToAnalyzerFrame,
  onRefreshDevices,
  onSelectDevice,
  onSelectPanel,
  onUpdateSession,
  onUpdateSettings,
  onViewportChange,
  panel,
  preferences,
  selectedCapabilities,
  selectedDevice,
  session,
}: {
  availableAnalyzers: AnalyzerLibraryChoice[];
  devices: DeviceInfo[];
  hostTools?: SidebarHostTools;
  standaloneRemote?: boolean;
  remote?: RemoteSidebarOptions;
  onChangePreferences: (updater: (current: UiPreferences) => UiPreferences) => void;
  onAddAnalyzer: (choiceOrName: AnalyzerLibraryChoice | string, backend?: DecoderBackendKind) => void;
  onAddRangeMeasurement: () => void;
  onAddMarkerPair: () => void;
  onAddSingleMarker: () => void;
  onChangeTimingMarkers: (updater: (markers: UiTimingMarker[]) => UiTimingMarker[], token?: string) => void;
  onUndoAnnotations: () => void;
  onDecodeAnalyzer: (analyzerId: string) => void;
  onEditAnalyzer: (analyzerId: string) => void;
  onGoToAnalyzerFrame: (analyzerId: string, frameIndex: number, zoom: boolean, frame?: DecodedFrame) => void;
  onRefreshDevices: () => void;
  onSelectDevice: (deviceId: string) => void;
  onSelectPanel: (panel: SidebarPanel | undefined) => void;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  onUpdateSettings: (patch: Partial<CaptureSettings>) => void;
  onViewportChange: (start: number, samples: number) => void;
  panel: SidebarPanel;
  preferences: UiPreferences;
  selectedCapabilities: HardwareCaptureCapabilities | null;
  selectedDevice: string;
  session: UiSession | null;
}) {
  const { t: panelsT } = useTranslation("panels");
  const meta = panelMeta[panel];
  return (
    <div className="sidebarPanelContent">
      {panel !== "extensions" && panel !== "notes" && panel !== "timingMarkers" && (
        <header className="sidebarPanelHeader">
          <span>
            <SaleaeSidebarIcon iconUrl={meta.iconUrl} />
            {panelsT(meta.labelKey)}
          </span>
        </header>
      )}
      {(panel === "devices" || panel === "recordingSettings" || panel === "advanced") && (
        <ThemeSettings
          themeId={preferences.themeId}
          onChange={(themeId) => onChangePreferences((current) => ({ ...current, themeId }))}
        />
      )}
      {panel === "devices" && session && (
        <DeviceSettingsPanel
          devices={devices}
          remote={Boolean(remote)}
          disabledReason={remote?.captureDisabledReason}
          onRefreshDevices={onRefreshDevices}
          onSelectDevice={onSelectDevice}
          onUpdateSession={onUpdateSession}
          onUpdateSettings={onUpdateSettings}
          selectedCapabilities={selectedCapabilities}
          selectedDevice={selectedDevice}
          session={session}
        />
      )}
      {panel === "recordingSettings" && session && (
        <RecordingSettingsPanel
          remote={Boolean(remote)}
          disabledReason={remote?.captureDisabledReason}
          onUpdateSession={onUpdateSession}
          onUpdateSettings={onUpdateSettings}
          selectedCapabilities={selectedCapabilities}
          session={session}
        />
      )}
      {panel === "analyzers" && session && (
        <AnalyzersPanel
          availableAnalyzers={availableAnalyzers}
          editDisabledReason={remote?.editDisabledReason}
          onAddAnalyzer={onAddAnalyzer}
          onDecodeAnalyzer={onDecodeAnalyzer}
          onEditAnalyzer={onEditAnalyzer}
          onGoToAnalyzerFrame={onGoToAnalyzerFrame}
          onUpdateSession={onUpdateSession}
          session={session}
        />
      )}
      {panel === "cursors" && session && (
        <CursorsPanel
          onUpdateSession={onUpdateSession}
          sampleRateHz={session.summary?.metadata.sample_rate_hz ?? session.settings.sample_rate_hz}
          session={session}
        />
      )}
      {panel === "measurements" && session && (
        <MeasurementsPanel
          onAdd={onAddRangeMeasurement}
          extensionsDisabledReason={remote && panelsT("disabledRemoteHostOnly")}
          onOpenExtensions={() => onSelectPanel("extensions")}
          onUpdateSession={onUpdateSession}
          onViewportChange={onViewportChange}
          session={session}
        />
      )}
      {panel === "timingMarkers" && session && (
        <TimingMarkersPanel
          editToken={workbenchEditToken(session.workbenchSnapshot)}
          canUndo={Boolean(session.workbenchSnapshot?.undo_batch_id)}
          onUndo={onUndoAnnotations}
          readOnlyReason={remote?.editDisabledReason}
          busy={session.busy}
          hasCapture={Boolean(session.summary)}
          markers={session.timingMarkers}
          onAddMarkerPair={onAddMarkerPair}
          onAddSingleMarker={onAddSingleMarker}
          onChangeMarkers={onChangeTimingMarkers}
          onMessage={(message) => onUpdateSession((current) => ({ ...current, message }))}
          onViewportChange={onViewportChange}
          placementActive={Boolean(session.timingMarkerPlacement)}
          sampleRateHz={session.summary?.metadata.sample_rate_hz ?? session.settings.sample_rate_hz}
          sessionId={session.id}
          totalSamples={session.summary?.metadata.sample_count ?? 0}
          viewportSamples={session.viewportSamples}
        />
      )}
      {panel === "extensions" && hostTools && (
        <ExtensionsPanel
          busy={Boolean(session?.busy)}
          extensions={hostTools.extensions}
          onChange={hostTools.onChangeExtensions}
          onNotify={hostTools.onNotify}
        />
      )}
      {panel === "notes" && session && (
        <CaptureNotesPanel
          notes={session.notes}
          readOnlyReason={remote?.editDisabledReason}
          onChange={(notes) => onUpdateSession((current) => ({ ...current, notes }))}
        />
      )}
      {panel === "mcp" && !standaloneRemote && <McpSettingsPanel />}
      {panel === "remote" && !standaloneRemote && (
        <RemoteSettingsPanel
          initialTab={hostTools?.desktopRemoteClient?.initialTab}
          connectedHosts={hostTools?.desktopRemoteClient?.connectedHosts}
          onConnectedInWindow={hostTools?.desktopRemoteClient?.onConnectedInWindow}
          onDisconnectHost={hostTools?.desktopRemoteClient?.onDisconnectHost}
        />
      )}
      {panel === "advanced" && hostTools && (
        <AdvancedOptionsPanel
          showHostLogging={!standaloneRemote}
          diagnostics={{
            captureBytes: session?.summary?.bytes ?? 0,
            memoryBufferBytes: session?.memoryUsage?.buffer_bytes ?? 0,
            memoryTotalBytes: session?.memoryUsage?.total_bytes ?? 0,
            sampleCount: session?.summary?.metadata.sample_count ?? 0,
            sampleRateHz: session?.summary?.metadata.sample_rate_hz ?? 0,
            sessionId: session?.id ?? null,
          }}
          logStatus={hostTools.logStatus}
          onChangePreferences={onChangePreferences}
          onClearLogs={hostTools.onClearLogs}
          onCopyLogFiles={hostTools.onCopyLogFiles}
          onCopyLogs={hostTools.onCopyLogs}
          onSaveLogs={hostTools.onSaveLogs}
          onReset={() => onChangePreferences(() => DEFAULT_UI_PREFERENCES)}
          preferences={preferences}
        />
      )}
    </div>
  );
}

function DeviceSettingsPanel({
  devices,
  disabledReason,
  remote = false,
  onRefreshDevices,
  onSelectDevice,
  onUpdateSession,
  onUpdateSettings,
  selectedCapabilities,
  selectedDevice,
  session,
}: {
  devices: DeviceInfo[];
  disabledReason?: string;
  remote?: boolean;
  onRefreshDevices: () => void;
  onSelectDevice: (deviceId: string) => void;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  onUpdateSettings: (patch: Partial<CaptureSettings>) => void;
  selectedCapabilities: HardwareCaptureCapabilities | null;
  selectedDevice: string;
  session: UiSession;
}) {
  const { t: deviceT } = useTranslation("device");
  const [showDeviceInfo, setShowDeviceInfo] = useState(false);
  const [pwmBusy, setPwmBusy] = useState(false);
  const selected = devices.find((device) => device.id === selectedDevice);
  const hostOnly = remote && selected?.kind !== "Fake" ? deviceT("remote:hostOnlyControl") : undefined;
  const activeBackendMode = backendCaptureMode(session.deviceSettings.captureMode);
  const maxDigitalChannels = maxChannelsForCapabilities(selectedCapabilities, activeBackendMode);
  const sampleRateOptions = sampleRateSelectOptionsForCapabilities(
    selectedCapabilities,
    activeBackendMode,
    session.settings.channel_count,
    session.settings.sample_rate_hz,
  );
  const thresholdOptions = isWebUsbRuntime()
    ? [1.8, 2, 2.5, 3.3, 5]
    : thresholdOptionsForCapabilities(selectedCapabilities, session.settings.threshold_volts);
  const channelCountOptions = channelCountOptionsForCapabilities(
    selectedCapabilities,
    activeBackendMode,
    session.settings.channel_count,
  );
  const webUsbDepths = [1_024, 16_384, 65_536, 262_144];
  const webUsbDepth = webUsbDepths.reduce((best, value) =>
    Math.abs(value - session.settings.sample_rate_hz * session.settings.duration_ms / 1000) <
      Math.abs(best - session.settings.sample_rate_hz * session.settings.duration_ms / 1000)
      ? value
      : best,
  webUsbDepths[0]);
  const deviceChannelCountOptions = isWebUsbRuntime()
    ? [4, 8, 16, 32].filter((count) => count <= (selectedCapabilities?.max_channels ?? 0))
    : channelCountOptions;
  const selectedChannelMode = selectedHardwareChannelMode(
    selectedCapabilities,
    activeBackendMode,
    session.settings.channel_count,
    session.settings.sample_rate_hz,
  );
  const enabledChannels = selected
    ? session.deviceSettings.digitalChannels.slice(0, maxDigitalChannels).filter(Boolean).length
    : session.settings.channel_count;
  const digitalChannels = Array.from(
    { length: maxDigitalChannels },
    (_, index) => session.deviceSettings.digitalChannels[index] ?? index < session.settings.channel_count,
  );
  const analogChannels = analogChannelsForCapabilities(selectedCapabilities, session.deviceSettings.analogChannels);
  const analogSampleRates = analogSampleRateOptionsForCapabilities(selectedCapabilities);

  function updateDeviceSettings(patch: Partial<UiDeviceSettings>) {
    onUpdateSession((current) => ({
      ...current,
      deviceSettings: {
        ...current.deviceSettings,
        ...patch,
        analogChannels: patch.analogChannels
          ? cloneAnalogChannels(patch.analogChannels)
          : cloneAnalogChannels(current.deviceSettings.analogChannels),
        digitalChannels: patch.digitalChannels
          ? [...patch.digitalChannels]
          : [...current.deviceSettings.digitalChannels],
      },
    }));
  }

  function setCaptureMode(mode: UiRecordingMode) {
    updateDeviceSettings({ captureMode: mode });
  }

  function setChannelCount(channelCount: number) {
    const nextSettings = clampCaptureSettingsToCapabilities(
      { ...session.settings, channel_count: channelCount, mode: activeBackendMode },
      selectedCapabilities,
    );
    onUpdateSettings({
      channel_count: nextSettings.channel_count,
      enabled_channels: Array.from({ length: nextSettings.channel_count }, (_, index) => index),
      sample_rate_hz: nextSettings.sample_rate_hz,
    });
    onUpdateSession((current) => ({
      ...current,
      deviceSettings: {
        ...current.deviceSettings,
        digitalChannels: makeDigitalChannels(nextSettings.channel_count),
        triggerChannel: Math.min(session.deviceSettings.triggerChannel, Math.max(0, nextSettings.channel_count - 1)),
      },
      hiddenDigitalChannels: makeHiddenDigitalChannels(),
    }));
  }

  function toggleDigitalChannel(index: number) {
    if (index >= maxDigitalChannels) return;
    const nextChannels = [...digitalChannels];
    nextChannels[index] = !nextChannels[index];
    const highestEnabled = highestEnabledDigitalChannel(nextChannels);
    const nextSettings = clampCaptureSettingsToCapabilities(
      { ...session.settings, channel_count: Math.max(1, highestEnabled + 1), mode: activeBackendMode },
      selectedCapabilities,
    );
    const nextEnabledChannels = enabledChannelIndexes(nextChannels, nextSettings.channel_count);
    onUpdateSettings({
      channel_count: nextSettings.channel_count,
      enabled_channels: nextEnabledChannels,
      sample_rate_hz: nextSettings.sample_rate_hz,
    });
    onUpdateSession((current) => ({
      ...current,
      deviceSettings: {
        ...current.deviceSettings,
        digitalChannels: nextChannels,
        triggerChannel: nextEnabledChannels.includes(current.deviceSettings.triggerChannel)
          ? current.deviceSettings.triggerChannel
          : (nextEnabledChannels[0] ?? 0),
      },
      hiddenDigitalChannels: nextChannels[index]
        ? makeHiddenDigitalChannels(current.hiddenDigitalChannels).map((hidden, hiddenIndex) =>
            hiddenIndex === index ? false : hidden,
          )
        : current.hiddenDigitalChannels,
      message: deviceT(nextChannels[index] ? "channelShown" : "channelHidden", { channel: `D${index}` }),
    }));
  }

  function selectAllDigitalChannels(enabled: boolean) {
    const nextCount = enabled ? maxDigitalChannels : 1;
    onUpdateSettings({
      channel_count: nextCount,
      enabled_channels: enabled ? Array.from({ length: nextCount }, (_, index) => index) : [],
    });
    onUpdateSession((current) => ({
      ...current,
      deviceSettings: {
        ...current.deviceSettings,
        digitalChannels: makeDigitalChannels(enabled ? nextCount : 0),
        triggerChannel: 0,
      },
      hiddenDigitalChannels: makeHiddenDigitalChannels(),
      message: enabled
        ? deviceT("allChannelsShown", { count: nextCount })
        : deviceT("allChannelsHidden"),
    }));
  }

  function updateAnalogDeviceChannel(index: number, patch: Partial<UiAnalogChannelSettings>) {
    const nextChannels = cloneAnalogChannels(analogChannels);
    const current = nextChannels[index];
    if (!current) return;
    nextChannels[index] = {
      ...current,
      ...patch,
      rangeVolts: Math.max(0.1, patch.rangeVolts ?? current.rangeVolts),
      viewRangeVolts: Math.max(0.1, patch.viewRangeVolts ?? current.viewRangeVolts),
    };
    updateDeviceSettings({ analogChannels: nextChannels });
  }

  function selectAllAnalogChannels(enabled: boolean) {
    updateDeviceSettings({
      analogChannels: analogChannels.map((channel) => ({ ...channel, enabled })),
    });
  }

  function toggleAnalogChannel(index: number) {
    updateAnalogDeviceChannel(index, { enabled: !analogChannels[index]?.enabled });
  }

  async function applyPwm0() {
    if (disabledReason || !selected || pwmBusy || session.busy) return;
    setPwmBusy(true);
    try {
      const configuration = await configurePwm(selectedDevice, {
        duty_percent: session.deviceSettings.pwmDutyPercent,
        enabled: session.deviceSettings.pwmEnabled,
        frequency_hz: session.deviceSettings.pwmFrequencyHz,
      });
      onUpdateSession((current) => ({
        ...current,
        deviceSettings: {
          ...current.deviceSettings,
          digitalChannels: [...current.deviceSettings.digitalChannels],
          pwmEffectiveDutyPercent: configuration.effective_duty_percent,
          pwmEffectiveFrequencyHz: configuration.effective_frequency_hz,
        },
        message: deviceT(configuration.enabled ? "pwmAppliedEnabled" : "pwmAppliedDisabled", {
          duty: trimNumber(configuration.effective_duty_percent),
          frequency: formatRate(configuration.effective_frequency_hz),
        }),
      }));
    } catch (error) {
      onUpdateSession((current) => ({ ...current, message: String(error) }));
    } finally {
      setPwmBusy(false);
    }
  }
  return (
    <div className="deviceSettingsPanel">
      <section className="deviceSettingsHeader">
        <div className="deviceSettingsTitle">
          <strong>{selected?.label ?? deviceT("disconnected")}</strong>
          <small>{selected?.kind === "Usb" ? deviceT("connectedLogicDevice") : deviceT("demoLogicDevice")}</small>
        </div>
        <button className="deviceSettingsSmallButton" onClick={() => setShowDeviceInfo((open) => !open)} type="button">
          {deviceT("deviceInformation")}
        </button>
      </section>

      {showDeviceInfo && (
        <section className="deviceInfoPanel">
          <InfoRow label={deviceT("deviceId")} value={selectedDevice} />
          <InfoRow label={deviceT("vidPid")} value={selected ? `${hex16(selected.vid)} / ${hex16(selected.pid)}` : "-"} />
          <InfoRow
            label={deviceT("usbAddress")}
            value={selected?.bus == null ? deviceT("simulation") : `${selected.bus}:${selected.address}`}
          />
          <InfoRow label={deviceT("usbSpeed")} value={selected?.usb_speed ?? "-"} />
          <InfoRow label={deviceT("manufacturer")} value={selected?.manufacturer ?? "-"} />
          <InfoRow label={deviceT("product")} value={selected?.product ?? "-"} />
          <InfoRow label={deviceT("profile")} value={selected?.profile_model ?? "-"} />
          <InfoRow label={deviceT("channelMode")} value={selectedChannelMode?.description ?? "-"} />
          <InfoRow label={deviceT("logicMode")} value={selected?.logic_mode == null ? "-" : hex32(selected.logic_mode)} />
          {selected?.probe_error && <InfoRow label={deviceT("probe")} value={selected.probe_error} />}
          <InfoRow label={deviceT("captureBuffer")} value={formatBytes(session.deviceSettings.bufferSizeMb * 1024 * 1024)} />
          <button className="deviceSettingsSmallButton" onClick={onRefreshDevices} type="button">
            <RefreshCw size={13} />
            {deviceT("refreshDevices")}
          </button>
        </section>
      )}

      <section className="deviceSettingsBlock">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("digital")}</span>
          <div className="deviceSettingsActions">
            <button type="button" onClick={() => selectAllDigitalChannels(true)}>
              {deviceT("all")}
            </button>
            <button type="button" onClick={() => selectAllDigitalChannels(false)}>
              {deviceT("clear")}
            </button>
          </div>
        </div>

        <div className="channelPickerGrid">
          {digitalChannels.map((enabled, index) => (
            <button
              className={`channelPickerButton ${enabled ? "enabled" : ""}`}
              key={index}
              onClick={() => toggleDigitalChannel(index)}
              style={
                {
                  "--channel-color": saleaeLegacyChannelColor(index),
                } as CSSProperties
              }
              title={deviceT(enabled ? "hideAndDisable" : "showAndEnable", { channel: `D${index}` })}
              type="button"
            >
              {index}
            </button>
          ))}
        </div>

        <div className="twoColumnFields captureInputRow">
          <label className="stack-field">
            <span>{deviceT("sampleRate")}</span>
            <select
              value={session.settings.sample_rate_hz}
              onChange={(event) => {
                const sample_rate_hz = Number(event.target.value);
                onUpdateSettings({
                  sample_rate_hz,
                  ...(isWebUsbRuntime() ? { duration_ms: (webUsbDepth / sample_rate_hz) * 1000 } : {}),
                });
              }}
            >
              {sampleRateOptions.map((rate) => (
                <option key={rate} value={rate}>
                  {formatRate(rate)}
                </option>
              ))}
            </select>
          </label>
          <ThresholdVoltageField
            disabled={session.busy || session.readOnly}
            onChange={(threshold_volts) => onUpdateSettings({ threshold_volts })}
            presets={thresholdOptions}
            value={session.settings.threshold_volts}
          />
        </div>
        <label className="stack-field">
          <span>{deviceT("activeChannels")}</span>
          <select value={session.settings.channel_count} onChange={(event) => setChannelCount(Number(event.target.value))}>
            {deviceChannelCountOptions.map((count) => (
              <option key={count} value={count}>
                {deviceT("digitalChannelCount", { count })}
              </option>
            ))}
          </select>
        </label>
        {isWebUsbRuntime() && (
          <label className="stack-field">
            <span>{deviceT("captureDepth")}</span>
            <select
              value={webUsbDepth}
              onChange={(event) => {
                const sampleCount = Number(event.target.value);
                onUpdateSettings({ duration_ms: (sampleCount / session.settings.sample_rate_hz) * 1000 });
              }}
            >
              {webUsbDepths.map((count) => (
                <option key={count} value={count}>{count.toLocaleString()} {deviceT("samples")}</option>
              ))}
            </select>
          </label>
        )}
        {isWebUsbRuntime() && selected?.kind === "Usb" && (
          <p className="deviceSettingsModeHint">{deviceT("webUsbCaptureHint")}</p>
        )}
        {selectedChannelMode && (
          <div className="deviceSettingsModeHint">{selectedChannelMode.description}</div>
        )}
      </section>

      {analogChannels.length > 0 && (
      <section className="deviceSettingsBlock analogDeviceSettingsBlock">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("analog")}</span>
          <div className="deviceSettingsActions">
            <button disabled={Boolean(hostOnly)} title={hostOnly} type="button" onClick={() => selectAllAnalogChannels(true)}>
              {deviceT("all")}
            </button>
            <button disabled={Boolean(hostOnly)} title={hostOnly} type="button" onClick={() => selectAllAnalogChannels(false)}>
              {deviceT("clear")}
            </button>
          </div>
        </div>
        <div className="channelPickerGrid">
          {analogChannels.map((channel, index) => (
            <button
              className={`channelPickerButton ${channel.enabled ? "enabled" : ""}`}
              disabled={Boolean(hostOnly)}
              key={index}
              onClick={() => toggleAnalogChannel(index)}
              style={{ "--channel-color": saleaeLegacyChannelColor(index, "A") } as CSSProperties}
              title={hostOnly ?? deviceT(channel.enabled ? "hideAndDisable" : "showAndEnable", { channel: `A${index}` })}
              type="button"
            >
              {index}
            </button>
          ))}
        </div>
        <label className="stack-field">
          <span>{deviceT("sampleRate")}</span>
          <select
            disabled={Boolean(hostOnly) || analogSampleRates.length === 0}
            title={hostOnly}
            value={session.deviceSettings.analogSampleRateHz}
            onChange={(event) => updateDeviceSettings({ analogSampleRateHz: Number(event.target.value) })}
          >
            {analogSampleRates.map((rate) => (
              <option key={rate} value={rate}>
                {formatRate(rate)}
              </option>
            ))}
          </select>
        </label>
      </section>
      )}

      {!isWebUsbRuntime() && <section className="deviceSettingsBlock">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("captureMode")}</span>
          <small>{session.deviceSettings.captureMode}</small>
        </div>
        <div className="modeButtonGroup">
          {(["FreeRun", "Timer", "Trigger"] as UiRecordingMode[]).map((mode) => (
            <button
              className={session.deviceSettings.captureMode === mode ? "active" : ""}
              disabled={Boolean(disabledReason)}
              title={disabledReason}
              key={mode}
              onClick={() => setCaptureMode(mode)}
              type="button"
            >
              {deviceT(mode === "FreeRun" ? "modeFreeRun" : mode === "Timer" ? "modeTimer" : "modeTrigger")}
            </button>
          ))}
        </div>

        {session.deviceSettings.captureMode === "Timer" && (
          <label className="stack-field">
            <span>{deviceT("afterTime")}</span>
            <input
              max={remote ? 60_000 : undefined}
              min={1}
              onChange={(event) => onUpdateSettings({ duration_ms: Number(event.target.value) })}
              type="number"
              value={session.settings.duration_ms}
            />
          </label>
        )}

        {session.deviceSettings.captureMode === "Trigger" && (
          <div className="triggerSettingsGrid">
            <TriggerSettingsEditor
              channelLabels={session.channelLabels}
              channelCount={session.settings.channel_count}
              conditions={session.deviceSettings.triggerConditions ?? []}
              edge={session.deviceSettings.triggerEdge}
              triggerChannel={session.deviceSettings.triggerChannel}
              onChange={(patch) => updateDeviceSettings(patch)}
            />
            <TriggerDurationField
              valueMs={session.deviceSettings.singleShotPostTriggerMs}
              onChange={(singleShotPostTriggerMs) => updateDeviceSettings({ singleShotPostTriggerMs })}
            />
          </div>
        )}
      </section>}

      {!isWebUsbRuntime() && <section className="deviceSettingsBlock compact">
        <label className="toggle-field panel-toggle">
          <input
            checked={session.deviceSettings.trimAfterCapture}
            disabled={Boolean(disabledReason)}
            title={disabledReason}
            onChange={(event) => updateDeviceSettings({ trimAfterCapture: event.target.checked })}
            type="checkbox"
          />
          {deviceT("trimAfterCapture")}
        </label>
        <label className="stack-field">
          <span>{deviceT("glitchFilter")}</span>
          <select
            onChange={(event) => updateDeviceSettings({ glitchFilterEnabled: event.target.value === "one-sample" })}
            value={session.deviceSettings.glitchFilterEnabled ? "one-sample" : "none"}
          >
            <option value="none">{deviceT("glitchNone")}</option>
            <option value="one-sample">{deviceT("glitchOneSample")}</option>
          </select>
        </label>
        <MemoryBufferSizeSetter
          bufferSizeMb={session.deviceSettings.bufferSizeMb}
          maxMb={remote ? 4096 : undefined}
          disabled={session.busy || session.readOnly}
          onChange={(bufferSizeMb) => {
            updateDeviceSettings({ bufferSizeMb });
            onUpdateSettings({ buffer_size_mb: bufferSizeMb });
          }}
        />
      </section>}

      {!isWebUsbRuntime() && !selectedDevice.includes("usb-kingst:") && <section className="deviceSettingsBlock compact">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("hardwareIo")}</span>
          <small>SigPilot</small>
        </div>
        <label className="stack-field">
          <span>{deviceT("extTriggerMode")}</span>
          <select
            disabled={Boolean(disabledReason)}
            title={disabledReason}
            value={session.deviceSettings.externalTriggerMode}
            onChange={(event) =>
              updateDeviceSettings({ externalTriggerMode: event.target.value as ExternalTriggerMode })
            }
          >
            {(
              [
                ["close", "extTriggerClose"],
                ["Rising", "extTriggerRising"],
                ["One", "extTriggerOne"],
                ["Falling", "extTriggerFalling"],
                ["Zero", "extTriggerZero"],
                ["Edge", "extTriggerEdge"],
              ] as [ExternalTriggerMode, string][]
            ).map(([value, labelKey]) => (
              <option key={value} value={value}>
                {deviceT(labelKey)}
              </option>
            ))}
          </select>
        </label>
        <label className="toggle-field panel-toggle">
          <input
            checked={session.deviceSettings.clockNegedge}
            onChange={(event) => updateDeviceSettings({ clockNegedge: event.target.checked })}
            type="checkbox"
          />
          {deviceT("usingClockNegedge")}
        </label>
        <label className="toggle-field panel-toggle">
          <input
            checked={session.deviceSettings.triggerOutEnabled}
            disabled={Boolean(disabledReason)}
            title={disabledReason}
            onChange={(event) => updateDeviceSettings({ triggerOutEnabled: event.target.checked })}
            type="checkbox"
          />
          {deviceT("enTriggerOut")}
        </label>
      </section>}

      {!isWebUsbRuntime() && <section className="deviceSettingsBlock compact">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("pwm0Output")}</span>
          <small>{deviceT(selectedDevice.includes("usb-kingst:") ? "pwm0Clock200" : "pwm0Clock")}</small>
        </div>
        <label className="toggle-field panel-toggle">
          <input
            checked={session.deviceSettings.pwmEnabled}
            disabled={Boolean(disabledReason)}
            title={disabledReason}
            onChange={(event) => updateDeviceSettings({ pwmEnabled: event.target.checked })}
            type="checkbox"
          />
          {deviceT("pwm0En")}
        </label>
        <div className="pwmSettingsGrid">
          <label className="stack-field">
            <span>{deviceT("pwm0Freq")}</span>
            <input
              disabled={Boolean(disabledReason)}
              title={disabledReason}
              max={selectedDevice.includes("usb-kingst:") ? 20_000_000 : 1_000_000}
              min={1}
              onChange={(event) => updateDeviceSettings({ pwmFrequencyHz: Number(event.target.value) })}
              step={1}
              type="number"
              value={session.deviceSettings.pwmFrequencyHz}
            />
          </label>
          <label className="stack-field">
            <span>{deviceT("pwm0Duty")}</span>
            <input
              disabled={Boolean(disabledReason)}
              title={disabledReason}
              max={100}
              min={0}
              onChange={(event) => updateDeviceSettings({ pwmDutyPercent: Number(event.target.value) })}
              step={1}
              type="number"
              value={session.deviceSettings.pwmDutyPercent}
            />
          </label>
        </div>
        {session.deviceSettings.pwmEffectiveFrequencyHz != null &&
          session.deviceSettings.pwmEffectiveDutyPercent != null && (
            <div className="pwmEffectiveValue">
              {deviceT("pwmEffective", {
                frequency: formatRate(session.deviceSettings.pwmEffectiveFrequencyHz),
                percent: trimNumber(session.deviceSettings.pwmEffectiveDutyPercent),
              })}
            </div>
          )}
        <button
          className="deviceSettingsSmallButton pwmApplyButton"
          disabled={Boolean(disabledReason) || !selected || pwmBusy || session.busy}
          title={disabledReason}
          onClick={() => void applyPwm0()}
          type="button"
        >
          <SlidersHorizontal size={13} />
          {pwmBusy ? deviceT("pwmApplying") : deviceT("applyPwm0")}
        </button>
      </section>}

      <section className="deviceSettingsBlock compact">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("connectedDevices")}</span>
          <small>{deviceT("activeCount", { count: enabledChannels })}</small>
        </div>
        <DeviceMenuRows
          devices={devices}
          onCreateSession={() => undefined}
          onRefreshDevices={onRefreshDevices}
          onSelectDevice={onSelectDevice}
          selectedDevice={selectedDevice}
        />
      </section>

      {(disabledReason || session.busy || session.readOnly) && (
        <div className="deviceSettingsDisabledOverlay">
          {disabledReason ?? (session.readOnly ? deviceT("readOnlySession") : deviceT("disabledDuringCapture"))}
        </div>
      )}
    </div>
  );
}

function MemoryBufferSizeSetter({
  bufferSizeMb,
  disabled,
  maxMb,
  onChange,
}: {
  bufferSizeMb: number;
  disabled: boolean;
  maxMb?: number;
  onChange: (bufferSizeMb: number) => void;
}) {
  const { t: deviceT } = useTranslation("device");
  const unit = maxMb === undefined ? 1024 : 1;
  const minVal = unit === 1024 ? 0.5 : 1;
  const step = unit === 1024 ? 0.5 : 1;
  const value = Math.max(minVal, Math.round((bufferSizeMb / unit) * 100) / 100);
  const [draftValue, setDraftValue] = useState(String(value));

  useEffect(() => {
    setDraftValue(String(value));
  }, [value]);

  function setValue(nextValue: number) {
    if (!Number.isFinite(nextValue)) return;
    const normalizedValue = Math.min(maxMb ?? Infinity, Math.max(minVal, unit === 1 ? Math.round(nextValue) : Math.round(nextValue * 100) / 100));
    setDraftValue(String(normalizedValue));
    onChange(Math.round(normalizedValue * unit));
  }

  function stepValue(direction: -1 | 1) {
    if (unit === 1024) {
      setValue(value + direction * 0.5);
      return;
    }
    if (direction > 0) {
      const delta = value < 64 ? 16 : 64;
      setValue(value < 16 ? 16 : value + delta);
    } else {
      const delta = value <= 64 ? 16 : 64;
      setValue(Math.max(1, value - delta));
    }
  }

  function commitDraftValue() {
    const parsedValue = Number(draftValue);
    if (!Number.isFinite(parsedValue)) {
      setDraftValue(String(value));
      return;
    }
    setValue(parsedValue);
  }

  return (
    <div className={`memoryBufferSizeSetter ${disabled ? "disabled" : ""}`}>
      <span className="memoryBufferSizeLabel">{deviceT("memoryBufferSize")}</span>
      <div className="memoryBufferValueSetter">
        <button
          aria-label={deviceT("decreaseMemoryBuffer")}
          disabled={disabled || value <= minVal}
          onClick={() => stepValue(-1)}
          title={deviceT("decreaseMemoryBuffer")}
          type="button"
        >
          <Minus size={16} strokeWidth={2.5} />
        </button>
        <label className="memoryBufferValueInput">
          <input
            aria-label={deviceT("memoryBufferSize")}
            disabled={disabled}
            min={minVal}
            max={maxMb}
            onBlur={commitDraftValue}
            onChange={(event) => setDraftValue(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") event.currentTarget.blur();
              if (event.key === "Escape") {
                setDraftValue(String(value));
                event.currentTarget.blur();
              }
            }}
            step={step}
            type="number"
            value={draftValue}
          />
          <span>{unit === 1024 ? "GB" : "MiB"}</span>
        </label>
        <button
          aria-label={deviceT("increaseMemoryBuffer")}
          disabled={disabled || (maxMb !== undefined && value >= maxMb)}
          onClick={() => stepValue(1)}
          title={deviceT("increaseMemoryBuffer")}
          type="button"
        >
          <Plus size={16} strokeWidth={2.5} />
        </button>
      </div>
    </div>
  );
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="deviceInfoRow">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function hex16(value: number) {
  return `0x${value.toString(16).padStart(4, "0").toUpperCase()}`;
}

function hex32(value: number) {
  return `0x${value.toString(16).padStart(8, "0").toUpperCase()}`;
}

function ThresholdVoltageField({
  disabled,
  onChange,
  presets,
  value,
}: {
  disabled: boolean;
  onChange: (value: number) => void;
  presets: number[];
  value: number;
}) {
  const { t: deviceT } = useTranslation("device");
  const [open, setOpen] = useState(false);
  const [text, setText] = useState(() => trimNumber(value));
  const hostRef = useRef<HTMLDivElement>(null);

  useEffect(() => setText(trimNumber(value)), [value]);
  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => {
      if (!hostRef.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [open]);

  function commit(raw: string) {
    const next = Number(raw);
    if (!Number.isFinite(next) || next < 0 || next > 6.668) return;
    onChange(next);
  }

  return (
    <label className="stack-field thresholdVoltageField">
      <span>{deviceT("threshold")}</span>
      <div className={`thresholdVoltageControl ${open ? "open" : ""}`} ref={hostRef}>
        <input
          aria-label={deviceT("thresholdVoltage")}
          disabled={disabled}
          inputMode="decimal"
          max={6.668}
          min={0}
          onBlur={(event) => commit(event.currentTarget.value)}
          onChange={(event) => {
            setText(event.currentTarget.value);
            commit(event.currentTarget.value);
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter") event.currentTarget.blur();
            if (event.key === "Escape") {
              setText(trimNumber(value));
              event.currentTarget.blur();
            }
          }}
          step={0.001}
          type="number"
          value={text}
        />
        <span>V</span>
        <button
          aria-expanded={open}
          aria-haspopup="listbox"
          disabled={disabled}
          onClick={() => setOpen((current) => !current)}
          title={deviceT("thresholdPresets")}
          type="button"
        >
          <ChevronDown size={14} />
        </button>
        {open && (
          <div className="thresholdVoltageMenu" role="listbox">
            {presets.map((preset) => (
              <button
                aria-selected={Math.abs(value - preset) < 0.0005}
                key={preset}
                onClick={() => {
                  setText(trimNumber(preset));
                  onChange(preset);
                  setOpen(false);
                }}
                role="option"
                type="button"
              >
                {trimNumber(preset)} V
              </button>
            ))}
          </div>
        )}
      </div>
    </label>
  );
}

function TriggerSettingsEditor({
  channelLabels,
  channelCount,
  conditions,
  edge,
  onChange,
  triggerChannel,
}: {
  channelLabels: string[];
  channelCount: number;
  conditions: UiTriggerCondition[];
  edge: UiTriggerEdge;
  onChange: (patch: Partial<UiDeviceSettings>) => void;
  triggerChannel: number;
}) {
  const { t: deviceT } = useTranslation("device");
  const channels = Array.from({ length: Math.max(1, channelCount) }, (_, index) => index);
  const activeConditions = channels.filter((channel) => channel !== triggerChannel && (conditions[channel] ?? "Ignore") !== "Ignore").length;
  function setCondition(channel: number, condition: UiTriggerCondition) {
    const next = Array.from({ length: 32 }, (_, index) => conditions[index] ?? "Ignore");
    next[channel] = next[channel] === condition ? "Ignore" : condition;
    onChange({ triggerConditions: next });
  }

  return (
    <div className="triggerEditor">
      <div className="triggerPatternRow">
        <div className="triggerEdgeChoices" role="group" aria-label={deviceT("triggerEdgeGroup")}>
          <TriggerEdgePicker edge={edge} onChange={onChange} />
        </div>
        <TriggerChannelPicker channelLabels={channelLabels} channels={channels} onChange={onChange} triggerChannel={triggerChannel} />
      </div>
      <details className="triggerConditions" open={activeConditions > 0}>
        <summary>
          {activeConditions > 0
            ? deviceT("otherChannelConditionsWithCount", { count: activeConditions })
            : deviceT("otherChannelConditions")}
        </summary>
        <div className="triggerConditionRows">
          {channels.filter((channel) => channel !== triggerChannel).map((channel) => {
            const condition = conditions[channel] ?? "Ignore";
            return (
              <div className="triggerConditionRow" key={channel}>
                <TriggerChannelIdentifier channel={channel} name={channelLabels[channel] ?? `D${channel}`} />
                <div
                  className="triggerConditionChoices"
                  role="group"
                  aria-label={deviceT("channelTriggerCondition", { channel: `D${channel}` })}
                >
                  {(["Low", "High"] as const).map((value) => (
                    <button
                      aria-pressed={condition === value}
                      className={condition === value ? "active" : ""}
                      key={value}
                      onClick={() => setCondition(channel, value)}
                      type="button"
                    >
                      {deviceT(value === "Low" ? "conditionLow" : "conditionHigh")}
                    </button>
                  ))}
                </div>
              </div>
            );
          })}
        </div>
      </details>
    </div>
  );
}

function TriggerEdgePicker({ edge, onChange }: {
  edge: UiTriggerEdge;
  onChange: (patch: Partial<UiDeviceSettings>) => void;
}) {
  const { t: deviceT } = useTranslation("device");
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { const close = (event: PointerEvent) => { if (!ref.current?.contains(event.target as Node)) setOpen(false); }; window.addEventListener("pointerdown", close); return () => window.removeEventListener("pointerdown", close); }, []);
  const options: Array<{ icon: string; label: UiTriggerEdge; labelKey: string; }> = [
    { icon: triggerRisingIcon, label: "Rising Edge", labelKey: "risingEdge" },
    { icon: triggerFallingIcon, label: "Falling Edge", labelKey: "fallingEdge" },
    { icon: triggerPulseHighIcon, label: "High Pulse", labelKey: "highPulse" },
    { icon: triggerPulseLowIcon, label: "Low Pulse", labelKey: "lowPulse" },
  ];
  const selected = options.find((option) => option.label === edge) ?? options[0];
  return <div className="triggerPicker" ref={ref}><button aria-expanded={open} aria-haspopup="listbox" onClick={() => setOpen(!open)} title={deviceT(selected.labelKey)} type="button"><TriggerTypeIcon icon={selected.icon} /><ChevronDown size={14} /></button>{open && <div className="triggerPickerMenu" role="listbox">{options.map((option) => <button aria-selected={edge === option.label} key={option.label} onClick={() => { onChange({ triggerEdge: option.label }); setOpen(false); }} role="option" type="button"><TriggerTypeIcon icon={option.icon} /><span>{deviceT(option.labelKey)}</span>{edge === option.label && <Check size={16} />}</button>)}</div>}</div>;
}

function TriggerChannelPicker({ channelLabels, channels, onChange, triggerChannel }: {
  channelLabels: string[];
  channels: number[];
  onChange: (patch: Partial<UiDeviceSettings>) => void;
  triggerChannel: number;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { const close = (event: PointerEvent) => { if (!ref.current?.contains(event.target as Node)) setOpen(false); }; window.addEventListener("pointerdown", close); return () => window.removeEventListener("pointerdown", close); }, []);
  const name = (channel: number) => channelLabels[channel] ?? `D${channel}`;
  return <div className="triggerChannelPicker" ref={ref}><button aria-expanded={open} aria-haspopup="listbox" onClick={() => setOpen(!open)} type="button"><TriggerChannelIdentifier channel={triggerChannel} name={name(triggerChannel)} /><ChevronDown size={14} /></button>{open && <div className="triggerChannelMenu" role="listbox">{channels.map((channel) => <button aria-selected={channel === triggerChannel} key={channel} onClick={() => { onChange({ triggerChannel: channel }); setOpen(false); }} role="option" type="button"><TriggerChannelIdentifier channel={channel} name={name(channel)} />{channel === triggerChannel && <Check size={16} />}</button>)}</div>}</div>;
}

function TriggerTypeIcon({ icon }: { icon: string }) {
  return <span aria-hidden="true" className="triggerTypeIcon" style={{ "--trigger-type-icon": `url(${icon})` } as CSSProperties} />;
}

function TriggerChannelIdentifier({ channel, name }: { channel: number; name: string }) {
  return <span className="triggerChannelIdentifier"><span className="triggerChannelNumber" style={{ color: saleaeLegacyChannelColor(channel) }}>{String(channel).padStart(2, "0")}.</span><span className="triggerChannelName">{name}</span></span>;
}

function TriggerDurationField({ onChange, valueMs }: { onChange: (valueMs: number) => void; valueMs: number }) {
  const { t: deviceT } = useTranslation("device");
  return <label className="stack-field triggerDurationField"><span>{deviceT("captureDurationAfterTrigger")}</span><div><input min={0.001} onChange={(event) => onChange(Math.max(1, Math.round(Number(event.target.value) * 1_000)))} step={0.001} type="number" value={trimNumber(valueMs / 1_000)} /><span>s</span></div></label>;
}

function RecordingSettingsPanel({
  disabledReason,
  remote = false,
  onUpdateSettings,
  onUpdateSession,
  selectedCapabilities,
  session,
}: {
  disabledReason?: string;
  remote?: boolean;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  onUpdateSettings: (patch: Partial<CaptureSettings>) => void;
  selectedCapabilities: HardwareCaptureCapabilities | null;
  session: UiSession;
}) {
  const { t: deviceT } = useTranslation("device");
  const activeBackendMode = backendCaptureMode(session.deviceSettings.captureMode);
  const sampleRateOptions = sampleRateSelectOptionsForCapabilities(
    selectedCapabilities,
    activeBackendMode,
    session.settings.channel_count,
    session.settings.sample_rate_hz,
  );
  const triggerSampleRateOptions = sampleRateSelectOptionsForCapabilities(
    selectedCapabilities,
    activeBackendMode,
    session.settings.channel_count,
    session.deviceSettings.triggerSamplingRateHz,
  );
  const selectedChannelMode = selectedHardwareChannelMode(
    selectedCapabilities,
    activeBackendMode,
    session.settings.channel_count,
    session.settings.sample_rate_hz,
  );

  function updateDeviceSettings(patch: Partial<UiDeviceSettings>) {
    onUpdateSession((current) => ({
      ...current,
      deviceSettings: {
        ...current.deviceSettings,
        ...patch,
        digitalChannels: [...current.deviceSettings.digitalChannels],
      },
    }));
  }

  function setCaptureMode(mode: UiRecordingMode) {
    updateDeviceSettings({ captureMode: mode });
  }

  return (
    <div className="recordingSettingsPanel">
      {isWebUsbRuntime() ? (
        <section className="deviceSettingsBlock">
          <div className="deviceSettingsBlockTitle">
            <span>{deviceT("webUsbCaptureTitle")}</span>
            <small>{deviceT("captureDepth")}</small>
          </div>
          <p className="deviceSettingsModeHint">{deviceT("webUsbCaptureHint")}</p>
        </section>
      ) : <section className="deviceSettingsBlock">
        <div className="deviceSettingsBlockTitle">
          <span>{deviceT("recordingType")}</span>
          <small>{selectedChannelMode?.description ?? session.deviceSettings.captureMode}</small>
        </div>
        <div className="recordingTypeGrid">
          {(["FreeRun", "Timer", "Trigger"] as UiRecordingMode[]).map((mode) => (
            <button
              className={session.deviceSettings.captureMode === mode ? "active" : ""}
              disabled={Boolean(disabledReason)}
              title={disabledReason}
              key={mode}
              onClick={() => setCaptureMode(mode)}
              type="button"
            >
              <span>{deviceT(mode === "FreeRun" ? "modeFreeRun" : mode === "Timer" ? "modeTimer" : "modeTrigger")}</span>
              <small>{deviceT(mode === "FreeRun" ? "modeFreeRunSub" : mode === "Timer" ? "modeTimerSub" : "modeTriggerSub")}</small>
            </button>
          ))}
        </div>
      </section>}

      {!isWebUsbRuntime() && session.deviceSettings.captureMode === "FreeRun" && (
        <section className="deviceSettingsBlock">
          <div className="deviceSettingsBlockTitle">
            <span>{deviceT("freeRunSettings")}</span>
            <small>{deviceT("continuous")}</small>
          </div>
          <label className="stack-field">
            <span>{deviceT("continuousSampleRate")}</span>
            <select
              disabled={Boolean(disabledReason)}
              value={session.settings.sample_rate_hz}
              onChange={(event) => onUpdateSettings({ sample_rate_hz: Number(event.target.value) })}
            >
              {sampleRateOptions.map((rate) => (
                <option key={rate} value={rate}>
                  {formatRate(rate)}
                </option>
              ))}
            </select>
          </label>
          <label className="toggle-field panel-toggle">
            <input
              checked={session.deviceSettings.trimAfterCapture}
              disabled={Boolean(disabledReason)}
              title={disabledReason}
              onChange={(event) => updateDeviceSettings({ trimAfterCapture: event.target.checked })}
              type="checkbox"
            />
            {deviceT("trimAfterCapture")}
          </label>
        </section>
      )}

      {!isWebUsbRuntime() && session.deviceSettings.captureMode === "Timer" && (
        <section className="deviceSettingsBlock">
          <div className="deviceSettingsBlockTitle">
            <span>{deviceT("timerSettings")}</span>
            <small>{formatRate(session.settings.sample_rate_hz)}</small>
          </div>
          <label className="stack-field">
            <span>{deviceT("stopAfterMs")}</span>
            <input
              disabled={Boolean(disabledReason)}
              max={remote ? 60_000 : undefined}
              min={1}
              onChange={(event) => onUpdateSettings({ duration_ms: Number(event.target.value) })}
              type="number"
              value={session.settings.duration_ms}
            />
          </label>
          <label className="stack-field">
            <span>{deviceT("sampleRate")}</span>
            <select
              disabled={Boolean(disabledReason)}
              value={session.settings.sample_rate_hz}
              onChange={(event) => onUpdateSettings({ sample_rate_hz: Number(event.target.value) })}
            >
              {sampleRateOptions.map((rate) => (
                <option key={rate} value={rate}>
                  {formatRate(rate)}
                </option>
              ))}
            </select>
          </label>
        </section>
      )}

      {!isWebUsbRuntime() && session.deviceSettings.captureMode === "Trigger" && (
        <>
          <section className="deviceSettingsBlock">
            <div className="deviceSettingsBlockTitle">
              <span>{deviceT("patternAndChannel")}</span>
              <small>{deviceT("digitalTrigger")}</small>
            </div>
            <TriggerSettingsEditor
              channelLabels={session.channelLabels}
              channelCount={session.settings.channel_count}
              conditions={session.deviceSettings.triggerConditions ?? []}
              edge={session.deviceSettings.triggerEdge}
              triggerChannel={session.deviceSettings.triggerChannel}
              onChange={(patch) => updateDeviceSettings(patch)}
            />
          </section>
          <section className="deviceSettingsBlock compact">
            <div className="deviceSettingsBlockTitle">
              <span>{deviceT("captureWindow")}</span>
              <small>{deviceT("stopsAfterTrigger")}</small>
            </div>
            <TriggerDurationField
              valueMs={session.deviceSettings.singleShotPostTriggerMs}
              onChange={(singleShotPostTriggerMs) => updateDeviceSettings({ singleShotPostTriggerMs })}
            />
          </section>
        </>
      )}
    </div>
  );
}

function AnalyzerWindowPlaceholder({ window, rowHeight, minWidth, children }: {
  window: ReturnType<typeof virtualListWindow>;
  rowHeight: number;
  minWidth?: number;
  children: ReactNode;
}) {
  // Preserve the same scroll extent while a page is in flight. Removing the
  // spacers here changes clientHeight/scrollTop and can trigger another fetch.
  return <>
    <div aria-hidden="true" className="analyzerVirtualSpacer" style={{ height: window.startPaddingPx, minWidth }} />
    <div className="analyzerWindowLoading" role="status" style={{ height: (window.end - window.start) * rowHeight, minWidth }}>
      {children}
    </div>
    <div aria-hidden="true" className="analyzerVirtualSpacer" style={{ height: window.endPaddingPx, minWidth }} />
  </>;
}

function AnalyzersPanel({
  availableAnalyzers,
  editDisabledReason,
  remote,
  onAddAnalyzer,
  onDecodeAnalyzer,
  onEditAnalyzer,
  onGoToAnalyzerFrame,
  onUpdateSession,
  session,
}: {
  availableAnalyzers: AnalyzerLibraryChoice[];
  editDisabledReason?: string;
  remote?: RemoteAnalyzerData;
  onAddAnalyzer: (choiceOrName: AnalyzerLibraryChoice | string, backend?: DecoderBackendKind) => void;
  onDecodeAnalyzer: (analyzerId: string) => void;
  onEditAnalyzer: (analyzerId: string) => void;
  onGoToAnalyzerFrame: (analyzerId: string, frameIndex: number, zoom: boolean, frame?: DecodedFrame) => void;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  session: UiSession;
}) {
  const { t: analyzerT } = useTranslation("analyzers");
  const [selectorOpen, setSelectorOpen] = useState(false);
  const [selectorAnchorRect, setSelectorAnchorRect] = useState<DOMRect | null>(null);
  const [activeAnalyzerMenu, setActiveAnalyzerMenu] = useState<{ analyzerId: string; anchorRect: DOMRect } | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [copyBusy, setCopyBusy] = useState(false);
  const [tableViewport, setTableViewport] = useState({ height: 0, scrollTop: 0 });
  const [tableBackendWindow, setTableBackendWindow] = useState<{
    end: number;
    key: string;
    roles: string[];
    rowCount: number;
    rows: AnalyzerFrameListRow[];
    start: number;
  } | null>(null);
  const [tableSearchBackendWindow, setTableSearchBackendWindow] = useState<{
    end: number;
    key: string;
    roles: string[];
    rowCount: number;
    rows: AnalyzerFrameListRow[];
    start: number;
  } | null>(null);
  const [terminalViewport, setTerminalViewport] = useState({ height: 0, scrollTop: 0 });
  const [terminalBackendWindow, setTerminalBackendWindow] = useState<{
    end: number;
    key: string;
    rowCount: number;
    rows: AnalyzerFrameListRow[];
    start: number;
  } | null>(null);
  const selectorButtonRef = useRef<HTMLButtonElement>(null);
  const tableBodyRef = useRef<HTMLDivElement>(null);
  const terminalBodyRef = useRef<HTMLDivElement>(null);
  const tableSearchHydrationSeqRef = useRef(0);
  const tableRequestQueue = useRef(new AnalyzerTableRequestQueue<AnalyzerFrameTableWindow>());

  function addAnalyzer(choice: AnalyzerLibraryChoice) {
    setSelectorOpen(false);
    setSelectorAnchorRect(null);
    onAddAnalyzer(choice);
  }

  function toggleAnalyzerSelector() {
    setActiveAnalyzerMenu(null);
    if (selectorOpen) {
      setSelectorOpen(false);
      setSelectorAnchorRect(null);
      return;
    }
    const rect = selectorButtonRef.current?.getBoundingClientRect();
    if (rect) setSelectorAnchorRect(rect);
    setSelectorOpen(true);
  }

  function removeAnalyzer(analyzerId: string) {
    onUpdateSession((current) => ({
      ...current,
      analyzers: current.analyzers.filter((analyzer) => analyzer.id !== analyzerId),
      message: analyzerT("analyzerRemoved"),
    }));
  }

  function moveAnalyzer(analyzerId: string, direction: -1 | 1) {
    onUpdateSession((current) => {
      const index = current.analyzers.findIndex((analyzer) => analyzer.id === analyzerId);
      const target = index + direction;
      if (index < 0 || target < 0 || target >= current.analyzers.length) return current;
      const analyzers = [...current.analyzers];
      [analyzers[index], analyzers[target]] = [analyzers[target], analyzers[index]];
      return { ...current, analyzers };
    });
  }

  function reorderAnalyzer(sourceIndex: number, destinationIndex: number) {
    if (sourceIndex === destinationIndex) return;
    onUpdateSession((current) => {
      if (
        sourceIndex < 0 ||
        sourceIndex >= current.analyzers.length ||
        destinationIndex < 0 ||
        destinationIndex >= current.analyzers.length
      ) {
        return current;
      }
      const analyzers = [...current.analyzers];
      const [moved] = analyzers.splice(sourceIndex, 1);
      analyzers.splice(destinationIndex, 0, moved);
      return { ...current, analyzers, message: analyzerT("analyzerMoved", { name: moved.name }) };
    });
  }

  function finishAnalyzerReorder(result: DropResult) {
    if (!result.destination) return;
    setActiveAnalyzerMenu(null);
    reorderAnalyzer(result.source.index, result.destination.index);
  }

  function updateAnalyzerItem(analyzerId: string, updater: (analyzer: UiAnalyzerInstance) => UiAnalyzerInstance) {
    onUpdateSession((current) => ({
      ...current,
      analyzers: current.analyzers.map((analyzer) => (analyzer.id === analyzerId ? updater(analyzer) : analyzer)),
    }));
  }

  const tableFrameSources = useMemo(
    () => analyzerFrameListSources(session.analyzers, "table"),
    [session.analyzers],
  );
  const tableFrameCount = useMemo(
    () => countAnalyzerFrameRows(tableFrameSources),
    [tableFrameSources],
  );
  const deferredSearchQuery = useDeferredValue(searchQuery);
  const normalizedSearch = deferredSearchQuery.trim().toLowerCase();
  const remoteRequests = useMemo(() => {
    if (!remote || remote.unavailableReason) return null;
    return session.analyzers.flatMap((analyzer) => {
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      return settings ? [{ analyzer, request: {
        analyzer_id: analyzer.id,
        analyzer_name: analyzer.name,
        backend: analyzer.decoderBackend,
        display_radix: analyzer.displayRadix,
        settings,
      } }] : [];
    });
  }, [Boolean(remote), remote?.unavailableReason, session.analyzers]);
  const remoteTableRequests = remoteRequests?.filter(({ analyzer }) => analyzer.showInDataTable) ?? [];
  const tableBackendRequests = useMemo(() => {
    if (session.analyzerDataPane !== "table" || normalizedSearch || !session.summary) return [];
    const enabledAnalyzers = session.analyzers.filter(
      (analyzer) =>
        analyzer.showInDataTable &&
        !analyzerHasLazyNativeFramePlaceholder(analyzer) &&
        Math.max(analyzer.decodedFrameCount, analyzer.decodedFrames.length) > 0 &&
        analyzer.decodedDecodeSignature === getAnalyzerDecodeSignature(analyzer, session.analyzers),
    );
    if (
      enabledAnalyzers.length === 0 ||
      !enabledAnalyzers.some(
        (analyzer) => !analyzer.decodedFramesComplete && analyzer.decodedFrameCount > 0,
      )
    ) {
      return [];
    }
    const requests = enabledAnalyzers.flatMap((analyzer) => {
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
      return [
        {
          analyzer,
          request: {
            analyzer_id: analyzer.id,
            analyzer_name: analyzer.name,
            backend: analyzer.decoderBackend,
            display_radix: analyzer.displayRadix,
            settings,
          },
        },
      ];
    });
    return requests.length === enabledAnalyzers.length ? requests : [];
  }, [
    normalizedSearch,
    session.analyzerDataPane,
    session.analyzers,
    session.summary,
  ]);
  const tableRequests = remote ? session.analyzerDataPane === "table" && !normalizedSearch ? remoteTableRequests : [] : tableBackendRequests;
  const tableBackendWindowEnabled = tableRequests.length > 0;
  // JSON strings compare by value: progress-only object replacements must not
  // refetch a page. Capture identity also prevents showing a previous capture's
  // rows when it happens to have the same analyzer settings and frame count.
  const tableCaptureKey = JSON.stringify([
    session.id,
    session.summary?.metadata.captured_at,
    session.summary?.metadata.sample_count,
    remote?.key,
  ]);
  const tableBackendRequestKey = JSON.stringify([
    tableCaptureKey,
    tableRequests.map(({ analyzer, request }) => [
      request, analyzer.color, analyzer.decodedFrameCount,
    ]),
  ]);
  const tableSearchBackendRequests = useMemo(() => {
    if (!normalizedSearch || session.analyzerDataPane !== "table" || !session.summary) return [];
    const enabledAnalyzers = session.analyzers.filter(
      (analyzer) =>
        analyzer.showInDataTable &&
        Math.max(analyzer.decodedFrameCount, analyzer.decodedFrames.length) > 0 &&
        analyzer.decodedDecodeSignature === getAnalyzerDecodeSignature(analyzer, session.analyzers),
    );
    if (enabledAnalyzers.length === 0) return [];
    if (
      !enabledAnalyzers.some(
        (analyzer) => !analyzer.decodedFramesComplete && analyzer.decodedFrameCount > 0,
      )
    ) {
      return [];
    }
    const requests = enabledAnalyzers.flatMap((analyzer) => {
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
      return [
        {
          analyzer,
          request: {
            analyzer_id: analyzer.id,
            analyzer_name: analyzer.name,
            backend: analyzer.decoderBackend,
            display_radix: analyzer.displayRadix,
            settings,
          },
        },
      ];
    });
    return requests.length === enabledAnalyzers.length ? requests : [];
  }, [normalizedSearch, session.analyzerDataPane, session.analyzers, session.summary]);
  const searchRequests = remote ? session.analyzerDataPane === "table" && normalizedSearch ? remoteTableRequests : [] : tableSearchBackendRequests;
  const tableSearchBackendWindowEnabled = searchRequests.length > 0;
  const tableSearchBackendRequestKey = JSON.stringify([
    tableCaptureKey,
    normalizedSearch,
    searchRequests.map(({ analyzer, request }) => [
      request, analyzer.color, analyzer.decodedFrameCount,
    ]),
  ]);
  const tableSearchHydrationRequests = useMemo(() => {
    if (remote || tableSearchBackendWindowEnabled) return [];
    if (!normalizedSearch || session.analyzerDataPane !== "table" || !session.summary) return [];
    return session.analyzers.flatMap((analyzer) => {
      if (
        !analyzer.showInDataTable ||
        analyzer.decodedFramesComplete ||
        analyzer.decodedFrameCount <= 0 ||
        analyzer.decodedDecodeSignature !== getAnalyzerDecodeSignature(analyzer, session.analyzers)
      ) {
        return [];
      }
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
      return [
        {
          analyzerId: analyzer.id,
          backend: analyzer.decoderBackend,
          settings,
          signature: getAnalyzerDecodeSignature(analyzer, session.analyzers),
        },
      ];
    });
  }, [
    normalizedSearch,
    session.analyzerDataPane,
    session.analyzers,
    session.summary,
    tableSearchBackendWindowEnabled,
    Boolean(remote),
  ]);
  const filteredTableFrameRefs = useMemo<AnalyzerFrameListRef[] | null>(() => {
    if (session.analyzerDataPane !== "table") return [];
    if (tableSearchBackendWindowEnabled) return null;
    if (!normalizedSearch) return null;
    const started = performance.now();
    const refs = filterAnalyzerFrameListRefs(tableFrameSources, (row) =>
      analyzerFrameRowSearchText(row).includes(normalizedSearch),
    );
    traceAnalyzerPerformance(
      "table_filter",
      started,
      `rows=${tableFrameCount} matches=${refs.length}`,
    );
    return refs;
  }, [
    normalizedSearch,
    session.analyzerDataPane,
    tableFrameCount,
    tableFrameSources,
    tableSearchBackendWindowEnabled,
  ]);
  const tableSearchBackendWindowMatches =
    tableSearchBackendWindowEnabled &&
    tableSearchBackendWindow?.key === tableSearchBackendRequestKey;
  const tableBackendWindowKeyMatches =
    tableBackendWindowEnabled &&
    tableBackendWindow?.key === tableBackendRequestKey;
  const filteredTableFrameCount = tableSearchBackendWindowEnabled
    ? tableSearchBackendWindowMatches && tableSearchBackendWindow
      ? tableSearchBackendWindow.rowCount
      : tableFrameCount
    : tableBackendWindowKeyMatches && tableBackendWindow
      ? tableBackendWindow.rowCount
    : filteredTableFrameRefs
      ? filteredTableFrameRefs.length
      : tableFrameCount;
  const tableDataColumns = useMemo(() => {
    if (session.analyzerDataPane !== "table") return [];
    if (tableSearchBackendWindowMatches && tableSearchBackendWindow) {
      return tableSearchBackendWindow.roles;
    }
    if (tableBackendWindowKeyMatches && tableBackendWindow) {
      return tableBackendWindow.roles;
    }
    return analyzerFrameListChannelRoles(tableFrameSources);
  }, [
    session.analyzerDataPane,
    tableBackendRequestKey,
    tableBackendWindow,
    tableBackendWindowKeyMatches,
    tableFrameSources,
    tableSearchBackendWindow,
    tableSearchBackendWindowMatches,
  ]);
  const { minWidth: tableMinimumWidth } = analyzerResultTableLayout(tableDataColumns.length);
  const syncTableVisibleRight = useCallback(() => {
    const table = tableBodyRef.current;
    if (!table) return;
    const visibleRight = Math.max(0, table.scrollWidth - table.clientWidth - table.scrollLeft);
    table.style.setProperty("--table-visible-right", `${visibleRight}px`);
  }, []);
  const syncTableViewport = useCallback(() => {
    const table = tableBodyRef.current;
    if (!table) return;
    const next = { height: table.clientHeight, scrollTop: table.scrollTop };
    setTableViewport((current) =>
      current.height === next.height && current.scrollTop === next.scrollTop ? current : next,
    );
  }, []);
  const handleTableScroll = useCallback(() => {
    syncTableVisibleRight();
    syncTableViewport();
  }, [syncTableViewport, syncTableVisibleRight]);
  const terminalFrameSources = useMemo(
    () => analyzerFrameListSources(session.analyzers, "terminal"),
    [session.analyzers],
  );
  const terminalFrameCount = useMemo(
    () => countAnalyzerFrameRows(terminalFrameSources),
    [terminalFrameSources],
  );
  const terminalBackendRequests = useMemo(() => {
    if (session.analyzerDataPane !== "terminal" || !session.summary) return [];
    const enabledAnalyzers = session.analyzers.filter(
      (analyzer) =>
        analyzer.streamToTerminal &&
        Math.max(analyzer.decodedFrameCount, analyzer.decodedFrames.length) > 0 &&
        analyzer.decodedDecodeSignature === getAnalyzerDecodeSignature(analyzer, session.analyzers),
    );
    if (
      enabledAnalyzers.length === 0 ||
      !enabledAnalyzers.some(
        (analyzer) => !analyzer.decodedFramesComplete && analyzer.decodedFrameCount > 0,
      )
    ) {
      return [];
    }
    const requests = enabledAnalyzers.flatMap((analyzer) => {
      const settings = analyzerDecodeSettings(analyzer, session.analyzers);
      if (!settings || !analyzerCanRunDecoder(analyzer)) return [];
      return [
        {
          analyzer,
          request: {
            analyzer_id: analyzer.id,
            analyzer_name: analyzer.name,
            backend: analyzer.decoderBackend,
            display_radix: analyzer.displayRadix,
            settings,
          },
        },
      ];
    });
    return requests.length === enabledAnalyzers.length ? requests : [];
  }, [session.analyzerDataPane, session.analyzers, session.summary]);
  const terminalRequests = remote ? session.analyzerDataPane === "terminal" ? remoteRequests?.filter(({ analyzer }) => analyzer.streamToTerminal) ?? [] : [] : terminalBackendRequests;
  const terminalBackendWindowEnabled = terminalRequests.length > 0;
  const terminalBackendRequestKey = JSON.stringify([
    tableCaptureKey,
    terminalRequests.map(({ analyzer, request }) => [
      request, analyzer.color, analyzer.decodedFrameCount,
    ]),
  ]);
  const syncTerminalViewport = useCallback(() => {
    const terminal = terminalBodyRef.current;
    if (!terminal) return;
    const next = { height: terminal.clientHeight, scrollTop: terminal.scrollTop };
    setTerminalViewport((current) =>
      current.height === next.height && current.scrollTop === next.scrollTop ? current : next,
    );
  }, []);
  const tableWindow = virtualListWindow(
    filteredTableFrameCount,
    ANALYZER_TABLE_ROW_HEIGHT_PX,
    tableViewport.scrollTop,
    tableViewport.height,
    ANALYZER_TABLE_HEADER_HEIGHT_PX,
    ANALYZER_LIST_OVERSCAN_ROWS,
  );
  const tableBackendWindowMatches =
    tableBackendWindowEnabled &&
    tableBackendWindow?.key === tableBackendRequestKey &&
    tableBackendWindow.start === tableWindow.start &&
    tableBackendWindow.end === tableWindow.end;
  const tableSearchBackendWindowRowsMatch =
    tableSearchBackendWindowEnabled &&
    tableSearchBackendWindow?.key === tableSearchBackendRequestKey &&
    tableSearchBackendWindow.start === tableWindow.start &&
    tableSearchBackendWindow.end === tableWindow.end;
  const visibleTableFrames = useMemo(
    () => {
      if (tableSearchBackendWindowRowsMatch && tableSearchBackendWindow) return tableSearchBackendWindow.rows;
      if (tableSearchBackendWindowEnabled) return [];
      if (tableBackendWindowMatches && tableBackendWindow) return tableBackendWindow.rows;
      if (tableBackendWindowEnabled) return [];
      return filteredTableFrameRefs
          ? analyzerFrameListRowsFromRefs(tableFrameSources, filteredTableFrameRefs, tableWindow.start, tableWindow.end)
          : analyzerFrameListRowsForWindow(tableFrameSources, tableWindow.start, tableWindow.end);
    },
    [
      filteredTableFrameRefs,
      tableBackendWindow,
      tableBackendWindowEnabled,
      tableBackendWindowMatches,
      tableFrameSources,
      tableSearchBackendWindow,
      tableSearchBackendWindowEnabled,
      tableSearchBackendWindowRowsMatch,
      tableWindow.end,
      tableWindow.start,
    ],
  );
  const terminalBackendWindowKeyMatches =
    terminalBackendWindowEnabled &&
    terminalBackendWindow?.key === terminalBackendRequestKey;
  const terminalEffectiveFrameCount =
    terminalBackendWindowKeyMatches && terminalBackendWindow
      ? terminalBackendWindow.rowCount
      : terminalFrameCount;
  const terminalWindow = virtualListWindow(
    terminalEffectiveFrameCount,
    ANALYZER_TERMINAL_ROW_HEIGHT_PX,
    terminalViewport.scrollTop,
    terminalViewport.height,
    0,
    ANALYZER_LIST_OVERSCAN_ROWS,
  );
  const terminalBackendWindowMatches =
    terminalBackendWindowKeyMatches &&
    terminalBackendWindow &&
    terminalBackendWindow.start === terminalWindow.start &&
    terminalBackendWindow.end === terminalWindow.end;
  const visibleTerminalFrames = useMemo(
    () => {
      if (terminalBackendWindowMatches && terminalBackendWindow) return terminalBackendWindow.rows;
      if (terminalBackendWindowEnabled) return [];
      return analyzerFrameListRowsForWindow(terminalFrameSources, terminalWindow.start, terminalWindow.end);
    },
    [
      terminalBackendWindow,
      terminalBackendWindowEnabled,
      terminalBackendWindowMatches,
      terminalFrameSources,
      terminalWindow.end,
      terminalWindow.start,
    ],
  );
  const sampleRateHz = session.summary?.metadata.sample_rate_hz ?? session.settings.sample_rate_hz;

  // Read request objects through a ref; only semantic keys/ranges schedule IPC.
  // Browsing, searching and terminal output share the same single-flight queue.
  const tableRequestContext = useRef({ tableRequests, searchRequests, terminalRequests, onUpdateSession, remote });
  tableRequestContext.current = { tableRequests, searchRequests, terminalRequests, onUpdateSession, remote };
  useEffect(() => {
    const queue = tableRequestQueue.current;
    const context = tableRequestContext.current;
    const terminal = session.analyzerDataPane === "terminal";
    const search = !terminal && Boolean(normalizedSearch);
    const enabled = terminal ? terminalBackendWindowEnabled : search ? tableSearchBackendWindowEnabled : tableBackendWindowEnabled;
    if (!enabled) {
      queue.clear();
      return;
    }
    const requests = terminal ? context.terminalRequests : search ? context.searchRequests : context.tableRequests;
    const key = terminal ? terminalBackendRequestKey : search ? tableSearchBackendRequestKey : tableBackendRequestKey;
    const start = terminal ? terminalWindow.start : tableWindow.start;
    const end = terminal ? terminalWindow.end : tableWindow.end;
    const analyzerById = new Map(requests.map(({ analyzer }) => [analyzer.id, analyzer]));
    const payload = requests.map(({ request }) => request);
    queue.request({
      key: JSON.stringify([terminal, search, key, start, end]),
      run: () => context.remote
        ? context.remote.readWindow(requests.map(({ analyzer }) => analyzer), search ? normalizedSearch : "", start, Math.max(start + 1, end))
        : search
        ? decodeAnalyzerFrameTableSearchWindow(session.id, payload, normalizedSearch, start, end)
        : decodeAnalyzerFrameTableWindow(session.id, payload, start, end),
      accept: (window) => {
        const rows = window.rows.flatMap((row): AnalyzerFrameListRow[] => {
          const analyzer = analyzerById.get(row.analyzer_id);
          return analyzer ? [{ analyzer, frame: row.frame, frameIndex: row.frame_index, frameNumber: row.frame_number }] : [];
        });
        const result = { end, key, roles: window.roles, rowCount: window.row_count, rows, start };
        if (terminal) setTerminalBackendWindow(result);
        else if (search) setTableSearchBackendWindow(result);
        else setTableBackendWindow(result);
      },
      reject: (error) => context.onUpdateSession((current) => ({ ...current, message: String(error) })),
    });
    return () => queue.clear();
  }, [
    session.id,
    session.analyzerDataPane,
    normalizedSearch,
    tableBackendRequestKey,
    tableSearchBackendRequestKey,
    terminalBackendRequestKey,
    tableBackendWindowEnabled,
    tableSearchBackendWindowEnabled,
    terminalBackendWindowEnabled,
    tableWindow.start,
    tableWindow.end,
    terminalWindow.start,
    terminalWindow.end,
  ]);

  useEffect(() => {
    if (tableSearchHydrationRequests.length === 0) return;
    const seq = tableSearchHydrationSeqRef.current + 1;
    tableSearchHydrationSeqRef.current = seq;
    const started = performance.now();
    void Promise.all(
      tableSearchHydrationRequests.map(async (request) => ({
        ...request,
        frames: normalizeDecodedFrameOrder(
          await decodeAnalyzerFrames(session.id, request.settings, request.backend),
        ),
      })),
    ).then((results) => {
      if (tableSearchHydrationSeqRef.current !== seq) return;
      const resultsByAnalyzer = new Map(results.map((result) => [result.analyzerId, result]));
      traceAnalyzerPerformance(
        "table_search_hydrate",
        started,
        `analyzers=${results.length} frames=${results.reduce((count, result) => count + result.frames.length, 0)}`,
      );
      onUpdateSession((current) => ({
        ...current,
        analyzers: current.analyzers.map((analyzer) => {
          const result = resultsByAnalyzer.get(analyzer.id);
          if (!result || getAnalyzerDecodeSignature(analyzer, current.analyzers) !== result.signature) return analyzer;
          return {
            ...analyzer,
            decodedFrameCount: result.frames.length,
            decodedFrames: result.frames,
            decodedFramesComplete: true,
            decodedDecodeSignature: result.signature,
          };
        }),
      }));
    }).catch((error) => {
      if (tableSearchHydrationSeqRef.current !== seq) return;
      onUpdateSession((current) => ({ ...current, message: String(error) }));
    });
  }, [onUpdateSession, session.id, tableSearchHydrationRequests]);

  async function copyAnalyzerData() {
    if (copyBusy) return;
    const browser = Boolean(remoteRuntimeForSession(session.id));
    setCopyBusy(true);
    try {
      const rows: string[] = [];
      let columns = tableDataColumns;
      const appendRow = ({ analyzer, frame, frameNumber }: AnalyzerFrameListRow) => {
        if (browser && rows.length >= 1000) throw new Error(analyzerT("remote:analysisExportLimit", { count: 1000 }));
        rows.push([
          frameNumber,
          frame.frame_type,
          formatSeconds(frame.start_sample / Math.max(1, sampleRateHz)),
          formatSeconds((frame.end_sample - frame.start_sample) / Math.max(1, sampleRateHz)),
          ...columns.map((role) => {
            const value = frame.channel_values.find((item) => item.role === role);
            return value ? formatAnalyzerChannelValue(analyzer, value) : "";
          }),
        ].join("\t"));
      };
      if (tableSearchBackendWindowEnabled || (tableBackendWindowEnabled && !filteredTableFrameRefs)) {
        const requests = tableSearchBackendWindowEnabled ? searchRequests : tableRequests;
        const payload = requests.map(({ request }) => request);
        const analyzerById = new Map(requests.map(({ analyzer }) => [analyzer.id, analyzer]));
        await visitAnalyzerTablePages(
          (start, end) => remote
            ? remote.readWindow(requests.map(({ analyzer }) => analyzer), normalizedSearch, start, end)
            : tableSearchBackendWindowEnabled
            ? decodeAnalyzerFrameTableSearchWindow(session.id, payload, normalizedSearch, start, end)
            : decodeAnalyzerFrameTableWindow(session.id, payload, start, end),
          (page) => {
            if ((browser || remote) && page.row_count > 1000) throw new Error(analyzerT("remote:analysisExportLimit", { count: 1000 }));
            columns = page.roles;
            for (const row of page.rows) {
              const analyzer = analyzerById.get(row.analyzer_id);
              if (analyzer) appendRow({ analyzer, frame: row.frame, frameIndex: row.frame_index, frameNumber: row.frame_number });
            }
          },
          browser || remote ? 100 : undefined,
        );
      } else if (filteredTableFrameRefs) {
        analyzerFrameListRowsFromRefs(tableFrameSources, filteredTableFrameRefs).forEach(appendRow);
      } else {
        forEachAnalyzerFrameListRow(tableFrameSources, appendRow);
      }
      const header = [analyzerT("frame"), analyzerT("type"), analyzerT("start"), analyzerT("duration"), ...columns].join("\t");
      const text = [header, ...rows].join("\n");
      if (browser) {
        await copyBrowserText(text, `${safeExportFileName(session.name)}-data.tsv`);
      } else {
        await navigator.clipboard?.writeText(text);
      }
    } catch (error) {
      onUpdateSession((current) => ({ ...current, message: String(error) }));
    } finally {
      setCopyBusy(false);
    }
  }

  async function exportAnalyzer(analyzerId: string, format: "csv" | "txt") {
    const analyzer = session.analyzers.find((item) => item.id === analyzerId);
    if (!analyzer || (!remote && Math.max(analyzer.decodedFrameCount, analyzer.decodedFrames.length) === 0)) return;
    try {
      const filename = `${safeExportFileName(session.name || "capture")}-${safeExportFileName(analyzer.name || analyzer.type)}.${format}`;
      if (remoteRuntimeForSession(session.id)) {
        const settings = analyzerDecodeSettings(analyzer, session.analyzers);
        if (!settings) return;
        const request = { analyzer_id: analyzer.id, analyzer_name: analyzer.name, backend: analyzer.decoderBackend,
          settings, display_radix: analyzer.displayRadix };
        const decodedFrames: DecodedFrame[] = [];
        await visitAnalyzerTablePages(
          (start, end) => decodeAnalyzerFrameTableWindow(session.id, [request], start, end),
          (page) => {
            if (page.row_count > 1000) throw new Error(analyzerT("remote:analysisExportLimit", { count: 1000 }));
            decodedFrames.push(...page.rows.map((row) => row.frame));
          },
          100,
        );
        if (!decodedFrames.length) return;
        const text = analyzerExportText({ ...analyzer, decodedFrames }, sampleRateHz, format);
        if (isTauriRuntime()) {
          const path = await saveDialog({
            defaultPath: filename,
            filters: [{ name: format.toUpperCase(), extensions: [format] }],
          });
          if (!path) return;
          await writeTextFile(path, text);
          onUpdateSession((current) => ({ ...current, message: i18n.t("status:analyzerExported", { format: format.toUpperCase() }) }));
        } else {
          saveBrowserFile(new Blob([text], { type: "text/plain;charset=utf-8" }), filename);
        }
        return;
      }
      let analyzerForExport = analyzer;
      if (!analyzer.decodedFramesComplete) {
        const settings = analyzerDecodeSettings(analyzer, session.analyzers);
        if (!settings || !analyzerCanRunDecoder(analyzer)) return;
        const frames = normalizeDecodedFrameOrder(
          await decodeAnalyzerFrames(session.id, settings, analyzer.decoderBackend),
        );
        analyzerForExport = {
          ...analyzer,
          decodedFrameCount: frames.length,
          decodedFrames: frames,
          decodedFramesComplete: true,
          decodedDecodeSignature: getAnalyzerDecodeSignature(analyzer, session.analyzers),
        };
        onUpdateSession((current) => ({
          ...current,
          analyzers: current.analyzers.map((item) => (item.id === analyzerId ? analyzerForExport : item)),
        }));
      }
      const path = await saveDialog({
        defaultPath: filename,
        filters: [
          {
            name: format === "csv" ? "CSV" : "Text",
            extensions: [format],
          },
        ],
      });
      if (!path) return;
      await writeTextFile(path, analyzerExportText(analyzerForExport, sampleRateHz, format));
      onUpdateSession((current) => ({
        ...current,
        message: `${analyzerForExport.name} ${format.toUpperCase()} exported`,
      }));
    } catch (error) {
      onUpdateSession((current) => ({ ...current, message: String(error) }));
    }
  }

  const highlightedFrame = session.analyzers
    .map((analyzer) => ({
      analyzerId: analyzer.id,
      frameIndex: analyzer.highlightedFrameIndex,
      }))
    .find(({ frameIndex }) => frameIndex !== null);
  // Frame detail: the highlighted frame resolved to its full backend frame,
  // held in memory first and fetched as a single backend row otherwise (the
  // table and terminal panes only keep a window of frames). The async answer
  // is keyed by analyzer + frame so a late reply cannot paint a stale frame.
  const highlightedAnalyzerId = highlightedFrame?.analyzerId ?? null;
  const highlightedFrameIndex = highlightedFrame?.frameIndex ?? null;
  const highlightedAnalyzer = useMemo(
    () =>
      highlightedAnalyzerId === null
        ? null
        : session.analyzers.find((analyzer) => analyzer.id === highlightedAnalyzerId) ?? null,
    [highlightedAnalyzerId, session.analyzers],
  );
  const analyzerFrameDetailLocal = useMemo(
    () =>
      resolveAnalyzerFrameDetail({
        analyzers: session.analyzers,
        analyzerId: highlightedAnalyzerId,
        frameIndex: highlightedFrameIndex,
        rows: visibleTableFrames,
      }),
    [highlightedAnalyzerId, highlightedFrameIndex, session.analyzers, visibleTableFrames],
  );
  const analyzerFrameDetailTargetKey =
    highlightedAnalyzerId !== null && highlightedFrameIndex !== null
      ? analyzerFrameDetailKey(highlightedAnalyzerId, highlightedFrameIndex) + (remote?.key ?? "")
      : "";
  const analyzerFrameDetailRequest = useMemo(() => {
    if (
      highlightedAnalyzer === null ||
      highlightedFrameIndex === null ||
      analyzerFrameDetailLocal !== null ||
      !session.summary ||
      remote?.unavailableReason ||
      !analyzerCanRunDecoder(highlightedAnalyzer)
    ) {
      return null;
    }
    const settings = analyzerDecodeSettings(highlightedAnalyzer, session.analyzers);
    if (!settings) return null;
    return {
      analyzer: highlightedAnalyzer,
      request: {
        analyzer_id: highlightedAnalyzer.id,
        analyzer_name: highlightedAnalyzer.name,
        backend: highlightedAnalyzer.decoderBackend,
        display_radix: highlightedAnalyzer.displayRadix,
        settings,
      },
    };
  }, [
    analyzerFrameDetailLocal,
    highlightedAnalyzer,
    highlightedFrameIndex,
    session.analyzers,
    session.summary,
    remote?.unavailableReason,
  ]);
  const [analyzerFrameDetailBackend, setAnalyzerFrameDetailBackend] = useState<{
    key: string;
    detail: AnalyzerFrameDetailData | null;
  } | null>(null);
  const analyzerFrameDetailSeqRef = useRef(0);

  useEffect(() => {
    if (analyzerFrameDetailRequest === null || highlightedFrameIndex === null) return;
    const targetKey = analyzerFrameDetailTargetKey;
    if (analyzerFrameDetailBackend?.key === targetKey) return;
    const { analyzer, request } = analyzerFrameDetailRequest;
    const seq = analyzerFrameDetailSeqRef.current + 1;
    analyzerFrameDetailSeqRef.current = seq;
    const reader = tableRequestContext.current.remote;
    void (reader ? reader.readWindow([analyzer], "", highlightedFrameIndex, highlightedFrameIndex + 1) : decodeAnalyzerFrameTableWindow(
      session.id,
      [request],
      highlightedFrameIndex,
      highlightedFrameIndex + 1,
    ))
      .then((window) => {
        if (analyzerFrameDetailSeqRef.current !== seq) return;
        const row = window.rows.find(
          (candidate) =>
            candidate.analyzer_id === analyzer.id && candidate.frame_index === highlightedFrameIndex,
        );
        setAnalyzerFrameDetailBackend({
          detail: row
            ? {
                analyzerId: analyzer.id,
                frame: row.frame,
                frameIndex: highlightedFrameIndex,
                frameNumber: row.frame_number,
              }
            : null,
          key: targetKey,
        });
      })
      .catch((error) => {
        if (analyzerFrameDetailSeqRef.current !== seq) return;
        setAnalyzerFrameDetailBackend({ detail: null, key: targetKey });
        onUpdateSession((current) => ({ ...current, message: String(error) }));
      });
    return () => { analyzerFrameDetailSeqRef.current += 1; };
  }, [
    analyzerFrameDetailBackend?.key,
    analyzerFrameDetailRequest,
    analyzerFrameDetailTargetKey,
    highlightedFrameIndex,
    onUpdateSession,
    session.id,
  ]);

  const analyzerFrameDetail =
    analyzerFrameDetailLocal ??
    (analyzerFrameDetailBackend?.key === analyzerFrameDetailTargetKey
      ? analyzerFrameDetailBackend.detail
      : null);
  const analyzerFrameDetailNeighborFrames = useMemo(
    () => analyzerFrameDetailNeighbors(highlightedAnalyzer, highlightedFrameIndex),
    [highlightedAnalyzer, highlightedFrameIndex],
  );

  function selectAnalyzerDetailFrame(analyzerId: string, frameIndex: number, frame?: DecodedFrame) {
    const localFrame =
      frame ??
      resolveAnalyzerFrameDetail({
        analyzers: session.analyzers,
        analyzerId,
        frameIndex,
        rows: visibleTableFrames,
      })?.frame;
    if (localFrame) {
      onGoToAnalyzerFrame(analyzerId, frameIndex, false, localFrame);
      return;
    }
    // Not loaded locally: still move the highlight, and let the detail panel
    // backfill the frame from the backend.
    onUpdateSession((current) => highlightAnalyzerFrameInSession(current, analyzerId, frameIndex));
  }

  function openAnalyzerDetailInTable(analyzerId: string, frameIndex: number) {
    onUpdateSession((current) => {
      const highlighted = highlightAnalyzerFrameInSession(current, analyzerId, frameIndex);
      return highlighted.analyzerDataPane === "table"
        ? highlighted
        : { ...highlighted, analyzerDataPane: "table" };
    });
  }
  const suggestedAnalyzers = availableAnalyzers.filter((choice) => !choice.catalogItem).slice(0, 4);
  const openAnalyzerMenu = activeAnalyzerMenu
    ? session.analyzers.find((analyzer) => analyzer.id === activeAnalyzerMenu.analyzerId) ?? null
    : null;

  useEffect(() => {
    if (!highlightedFrame || session.analyzerDataPane !== "table") return;
    const targetIndex = normalizedSearch
      ? findAnalyzerFrameRefPosition(
          tableFrameSources,
          filteredTableFrameRefs ?? [],
          highlightedFrame.analyzerId,
          highlightedFrame.frameIndex,
        )
      : findAnalyzerFrameRowPosition(tableFrameSources, highlightedFrame.analyzerId, highlightedFrame.frameIndex);
    const table = tableBodyRef.current;
    if (!table || targetIndex < 0) return;
    const rowTop = ANALYZER_TABLE_HEADER_HEIGHT_PX + targetIndex * ANALYZER_TABLE_ROW_HEIGHT_PX;
    const rowBottom = rowTop + ANALYZER_TABLE_ROW_HEIGHT_PX;
    const visibleTop = table.scrollTop + ANALYZER_TABLE_HEADER_HEIGHT_PX;
    const visibleBottom = table.scrollTop + table.clientHeight;
    if (rowTop < visibleTop) {
      table.scrollTop = Math.max(0, rowTop - ANALYZER_TABLE_HEADER_HEIGHT_PX);
    } else if (rowBottom > visibleBottom) {
      table.scrollTop = Math.max(0, rowBottom - table.clientHeight);
    }
    syncTableViewport();
  }, [
    filteredTableFrameRefs,
    highlightedFrame?.analyzerId,
    highlightedFrame?.frameIndex,
    normalizedSearch,
    session.analyzerDataPane,
    tableFrameSources,
    syncTableViewport,
  ]);

  useLayoutEffect(() => {
    if (session.analyzerDataPane !== "table") return;
    const table = tableBodyRef.current;
    if (!table) return;
    const contentHeight =
      ANALYZER_TABLE_HEADER_HEIGHT_PX + filteredTableFrameCount * ANALYZER_TABLE_ROW_HEIGHT_PX;
    const maximumScrollTop = Math.max(0, contentHeight - table.clientHeight);
    if (table.scrollTop > maximumScrollTop) table.scrollTop = maximumScrollTop;
    syncTableViewport();
  }, [filteredTableFrameCount, session.analyzerDataPane, syncTableViewport]);

  useEffect(() => {
    if (session.analyzerDataPane !== "table") return;
    const table = tableBodyRef.current;
    if (!table) return;
    const syncTable = () => {
      syncTableVisibleRight();
      syncTableViewport();
    };
    const observer = new ResizeObserver(syncTable);
    observer.observe(table);
    const frame = window.requestAnimationFrame(syncTable);
    return () => {
      observer.disconnect();
      window.cancelAnimationFrame(frame);
    };
  }, [session.analyzerDataPane, syncTableViewport, syncTableVisibleRight, tableMinimumWidth]);

  useEffect(() => {
    if (session.analyzerDataPane !== "terminal") return;
    const terminal = terminalBodyRef.current;
    if (!terminal) return;
    const observer = new ResizeObserver(syncTerminalViewport);
    observer.observe(terminal);
    const frame = window.requestAnimationFrame(syncTerminalViewport);
    return () => {
      observer.disconnect();
      window.cancelAnimationFrame(frame);
    };
  }, [session.analyzerDataPane, syncTerminalViewport]);

  useEffect(() => {
    if (!selectorOpen && !activeAnalyzerMenu) return;
    const close = () => {
      setSelectorOpen(false);
      setSelectorAnchorRect(null);
      setActiveAnalyzerMenu(null);
    };
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [activeAnalyzerMenu, selectorOpen]);

  return (
    <div className="analyzersSidebarPanel">
      <section className="analyzersSelectorSection">
        <div className="sidebarTitleRow">
          <div className="sidebarTitleText">{analyzerT("analyzers")}</div>
          <button
            aria-label={analyzerT("remote:addAnalyzer")}
            aria-expanded={selectorOpen}
            aria-haspopup="menu"
            className={`sidebarCircleButton ${selectorOpen ? "active" : ""}`}
            onClick={toggleAnalyzerSelector}
            disabled={Boolean(editDisabledReason || remote?.addDisabledReason)}
            title={editDisabledReason ?? remote?.addDisabledReason}
            ref={selectorButtonRef}
            type="button"
          >
            <Plus size={13} />
          </button>
        </div>
        {(editDisabledReason || remote?.addDisabledReason) && <p className="deviceSettingsModeHint">{editDisabledReason ?? remote?.addDisabledReason}</p>}
        {session.analyzers.some((analyzer) => analyzer.hla) && <button type="button"
          onClick={() => void cancelHlaDecodes(session.id).then(() => onUpdateSession((current) => ({ ...current,
            message: "Running HLA decodes cancelled", analyzers: current.analyzers.map((analyzer) => analyzer.hla
              ? { ...analyzer, decodeBusy: false, renderBusy: false, decodeProgress: 0, renderProgress: 0 } : analyzer),
          }))).catch((error) => onUpdateSession((current) => ({ ...current, message: String(error) })))}>
          Cancel running HLA decodes
        </button>}

        {selectorOpen && selectorAnchorRect && !editDisabledReason && (
          <AnalyzerSelectionPopover
            anchorRect={selectorAnchorRect}
            choices={availableAnalyzers}
            onClose={() => {
              setSelectorOpen(false);
              setSelectorAnchorRect(null);
            }}
            onSelect={addAnalyzer}
          />
        )}

        {session.analyzers.length === 0 ? (
          <div className="suggestedAnalyzers">
            <div className="suggestedAnalyzersTitle">{analyzerT("suggestedAnalyzers")}</div>
            {suggestedAnalyzers.map((choice) => (
              <button
                className="suggestedAnalyzerItem"
                disabled={Boolean(editDisabledReason || remote?.addDisabledReason || choice.disabledReason)}
                key={analyzerCatalogChoiceKey(choice)}
                onClick={() => addAnalyzer(choice)}
                type="button"
              >
                <SlidersHorizontal size={13} />
                <span>{choice.name}</span>
                <small>{choice.source}</small>
              </button>
            ))}
          </div>
        ) : (
          <DragDropContext onDragEnd={finishAnalyzerReorder} onDragStart={() => setActiveAnalyzerMenu(null)}>
            <StrictModeDroppable droppableId={`analyzer-list-${session.id}`}>
              {(droppableProvided) => (
                <div
                  className="activeAnalyzerList"
                  ref={droppableProvided.innerRef}
                  {...droppableProvided.droppableProps}
                >
                  {session.analyzers.map((analyzer, index) => (
                    <Draggable draggableId={analyzer.id} index={index} key={analyzer.id} isDragDisabled={Boolean(editDisabledReason)}>
                      {(draggableProvided, draggableSnapshot) => {
                        const analyzerBusy = analyzer.decodeBusy || analyzer.renderBusy;
                        const analyzerProgress = analyzer.renderBusy
                          ? analyzer.renderProgress
                          : analyzer.decodeBusy
                            ? analyzer.decodeProgress
                            : Math.max(analyzer.decodeProgress, analyzer.renderProgress);
                        const analyzerComplete = !analyzerBusy && analyzerProgress >= 100;
                        return (
                          <div
                            className={`activeAnalyzerItem ${draggableSnapshot.isDragging ? "dragging" : ""}`}
                            ref={draggableProvided.innerRef}
                            {...draggableProvided.draggableProps}
                            style={{
                              ...draggableProvided.draggableProps.style,
                              zIndex: draggableSnapshot.isDragging ? 5000 : undefined,
                            }}
                          >
                            <div className="activeAnalyzerHeader">
                              <span
                                aria-label={analyzerT("moveAnalyzer", { name: analyzer.name })}
                                className="analyzerDragHandle"
                                title={analyzerT("dragToReorder")}
                                {...draggableProvided.dragHandleProps}
                              >
                                <GripVertical size={13} />
                              </span>
                              <span className="analyzerColorIndicator" style={{ background: analyzer.color }} />
                              <button className="analyzerNameButton" onDoubleClick={() => onEditAnalyzer(analyzer.id)} type="button">
                                <strong title={analyzer.nativeCatalogDescription ?? analyzer.type}>{analyzer.name}</strong>
                                <small>
                                  {decoderBackendLabel(analyzer.decoderBackend)} · {analyzerPhysicalChannelSummary(analyzer, analyzerT)}
                                  {analyzer.nativeRunnerStatus === "catalog_only" ? analyzerT("catalogOnly") : ""}
                                </small>
                              </button>
                              <span
                                aria-label={
                                  analyzerBusy
                                    ? analyzerT("decodedPercentAria", { percent: Math.round(analyzerProgress) })
                                    : analyzerComplete
                                      ? analyzerT("decoderComplete")
                                      : analyzerT("decoderIdle")
                                }
                                className={`analyzerDecodeStatus ${analyzerBusy ? "busy" : ""} ${analyzerComplete ? "complete" : ""}`}
                                title={
                                  analyzerBusy
                                    ? analyzerT("decodingPercent", { percent: Math.round(analyzerProgress) })
                                    : analyzerComplete
                                      ? analyzerT("decodingComplete")
                                      : analyzerT("decoderIdle")
                                }
                              >
                                {analyzerBusy ? (
                                  <span className="analyzerDecodeProgressBadge">
                                    <AnalyzerProgressRing value={analyzerProgress} />
                                    <span>{Math.round(analyzerProgress)}%</span>
                                  </span>
                                ) : analyzerComplete ? (
                                  <span className="analyzerDecodeCompleteBadge">
                                    <Check size={13} />
                                  </span>
                                ) : null}
                              </span>
                              <button
                                aria-expanded={activeAnalyzerMenu?.analyzerId === analyzer.id}
                                aria-haspopup="menu"
                                className={`analyzerKebabButton ${activeAnalyzerMenu?.analyzerId === analyzer.id ? "active" : ""}`}
                                onClick={(event) => {
                                  event.stopPropagation();
                                  const rect = event.currentTarget.getBoundingClientRect();
                                  setSelectorOpen(false);
                                  setSelectorAnchorRect(null);
                                  setActiveAnalyzerMenu((current) =>
                                    current?.analyzerId === analyzer.id ? null : { analyzerId: analyzer.id, anchorRect: rect },
                                  );
                                }}
                                title={analyzerT("analyzerMenu")}
                                type="button"
                              >
                                <MoreVertical size={15} />
                              </button>
                            </div>
                            {analyzer.hla && !analyzerDecodeSettings(analyzer, session.analyzers) &&
                              <p role="alert">HLA input or settings are invalid. Open settings to select a Saleae Native UART, I2C or SPI input.</p>}
                            {remote?.errors.get(analyzer.id) && <p role="alert">{remote.errors.get(analyzer.id)}</p>}
                          </div>
                        );
                      }}
                    </Draggable>
                  ))}
                  {droppableProvided.placeholder}
                </div>
              )}
            </StrictModeDroppable>
          </DragDropContext>
        )}
        {activeAnalyzerMenu && openAnalyzerMenu && (
          <AnalyzerItemMenu
            anchorRect={activeAnalyzerMenu.anchorRect}
            analyzer={openAnalyzerMenu}
            editDisabledReason={editDisabledReason}
            canMoveDown={
              session.analyzers.findIndex((candidate) => candidate.id === openAnalyzerMenu.id) <
              session.analyzers.length - 1
            }
            canMoveUp={session.analyzers.findIndex((candidate) => candidate.id === openAnalyzerMenu.id) > 0}
            canRestart={Boolean(session.summary) && !remote?.unavailableReason && !openAnalyzerMenu.decodeBusy && analyzerCanRunDecoder(openAnalyzerMenu)}
            canExport={remote ? !remote.unavailableReason && !remote.errors.has(openAnalyzerMenu.id) : undefined}
            onClose={() => setActiveAnalyzerMenu(null)}
            onDelete={() => removeAnalyzer(openAnalyzerMenu.id)}
            onEdit={() => onEditAnalyzer(openAnalyzerMenu.id)}
            onExport={(format) => void exportAnalyzer(openAnalyzerMenu.id, format)}
            onMove={(direction) => moveAnalyzer(openAnalyzerMenu.id, direction)}
            onRestart={() => onDecodeAnalyzer(openAnalyzerMenu.id)}
            onUpdate={(updater) => updateAnalyzerItem(openAnalyzerMenu.id, updater)}
          />
        )}
      </section>

      <AnalyzerTriggerView
        onUpdateSession={onUpdateSession}
        session={session}
      />

      <section className="analyzerDataSection">
        <div className="sidebarTitleRow tight">
          <div className="sidebarTitleText">
            {analyzerT("data")}
            <small>{session.analyzerDataPane === "terminal" ? terminalEffectiveFrameCount : filteredTableFrameCount}</small>
          </div>
          <div className="dataPaneButtons">
            <button
              className={session.analyzerDataPane === "table" ? "active" : ""}
              onClick={() => onUpdateSession((current) => ({ ...current, analyzerDataPane: "table" }))}
              title={analyzerT("dataTable")}
              type="button"
            >
              <Table2 size={13} />
            </button>
            <button
              className={session.analyzerDataPane === "terminal" ? "active" : ""}
              onClick={() => onUpdateSession((current) => ({ ...current, analyzerDataPane: "terminal" }))}
              title={analyzerT("terminal")}
              type="button"
            >
              <Terminal size={13} />
            </button>
          </div>
        </div>

        <AnalyzerFrameDetail
          analyzer={highlightedAnalyzer}
          detail={analyzerFrameDetail}
          neighbors={analyzerFrameDetailNeighborFrames}
          onOpenInTable={openAnalyzerDetailInTable}
          onSelectFrame={selectAnalyzerDetailFrame}
          sampleRateHz={sampleRateHz}
        />

        {session.analyzerDataPane === "table" ? (
          <div className="analyzerDataTable">
            <div className="analyzerDataToolbar">
              <div className="analyzerSearchField">
                <Search size={13} />
                <input
                  aria-label={analyzerT("searchAnalyzerResults")}
                  onChange={(event) => setSearchQuery(event.target.value)}
                  placeholder={analyzerT("typeToSearch")}
                  type="search"
                  maxLength={remote ? 128 : undefined}
                  value={searchQuery}
                />
              </div>
              <button
                aria-label={analyzerT("copyAnalyzerData")}
                disabled={copyBusy || filteredTableFrameCount === 0}
                onClick={() => void copyAnalyzerData()}
                title={analyzerT("copy")}
                type="button"
              >
                <Copy size={12} />
              </button>
            </div>
            <div className="analyzerFramesList" onScroll={handleTableScroll} ref={tableBodyRef}>
              <AnalyzerResultHeader columns={tableDataColumns} />
              {session.analyzers.length === 0 ? (
                <div className="empty-result">{analyzerT("noAnalyzers")}</div>
              ) : tableFrameCount === 0 && (!remote || (!tableBackendWindowEnabled && !tableSearchBackendWindowEnabled) || (tableBackendWindowKeyMatches && filteredTableFrameCount === 0)) ? (
                <div className="empty-result">
                  {session.analyzers.some((analyzer) => analyzer.decodeBusy) ? analyzerT("analyzing") : analyzerT("noFrames")}
                </div>
              ) : tableSearchBackendWindowEnabled && !tableSearchBackendWindowRowsMatch ? (
                <AnalyzerWindowPlaceholder window={tableWindow} rowHeight={ANALYZER_TABLE_ROW_HEIGHT_PX} minWidth={tableMinimumWidth}>{analyzerT("loadingMatchingData")}</AnalyzerWindowPlaceholder>
              ) : filteredTableFrameCount === 0 ? (
                <div className="empty-result">{analyzerT("noMatchingFrames")}</div>
              ) : tableBackendWindowEnabled && !tableBackendWindowMatches ? (
                <AnalyzerWindowPlaceholder window={tableWindow} rowHeight={ANALYZER_TABLE_ROW_HEIGHT_PX} minWidth={tableMinimumWidth}>{analyzerT("loadingData")}</AnalyzerWindowPlaceholder>
              ) : (
                <>
                  <div
                    aria-hidden="true"
                    className="analyzerVirtualSpacer"
                    style={{ height: tableWindow.startPaddingPx, minWidth: tableMinimumWidth }}
                  />
                  {visibleTableFrames.map(({ analyzer, frame, frameIndex, frameNumber }) => {
                    const selected =
                      highlightedFrame?.analyzerId === analyzer.id && highlightedFrame.frameIndex === frameIndex;
                    return (
                      <AnalyzerResultRow
                        analyzer={analyzer}
                        columns={tableDataColumns}
                        frame={frame}
                        frameIndex={frameIndex}
                        frameNumber={frameNumber}
                        key={`${analyzer.id}-${frame.start_sample}-${frameIndex}`}
                        onSelect={() =>
                          onUpdateSession((current) =>
                            highlightAnalyzerFrameInSession(current, analyzer.id, frameIndex),
                          )
                        }
                        onGoTo={(zoom) => onGoToAnalyzerFrame(analyzer.id, frameIndex, zoom, frame)}
                        query={deferredSearchQuery}
                        sampleRateHz={sampleRateHz}
                        selected={selected}
                      />
                    );
                  })}
                  <div
                    aria-hidden="true"
                    className="analyzerVirtualSpacer"
                    style={{ height: tableWindow.endPaddingPx, minWidth: tableMinimumWidth }}
                  />
                </>
              )}
            </div>
          </div>
        ) : (
          <div className="analyzerTerminal" onScroll={syncTerminalViewport} ref={terminalBodyRef}>
            {terminalEffectiveFrameCount === 0 ? (
              <div className="empty-result">{analyzerT("noTerminalData")}</div>
            ) : terminalBackendWindowEnabled && !terminalBackendWindowMatches ? (
              <AnalyzerWindowPlaceholder window={terminalWindow} rowHeight={ANALYZER_TERMINAL_ROW_HEIGHT_PX}>{analyzerT("loadingTerminalData")}</AnalyzerWindowPlaceholder>
            ) : (
              <>
                <div
                  aria-hidden="true"
                  className="analyzerVirtualSpacer"
                  style={{ height: terminalWindow.startPaddingPx }}
                />
                {visibleTerminalFrames.map(({ analyzer, frame, frameIndex, frameNumber }) => (
                  <div className="terminalLine" key={`${analyzer.id}-${frame.start_sample}-${frameIndex}`}>
                    <span>#{frameNumber}</span>
                    <span>{formatSamples(frame.start_sample)}</span>
                    <strong>{formatAnalyzerFrameLabel(analyzer, frame)}</strong>
                  </div>
                ))}
                <div
                  aria-hidden="true"
                  className="analyzerVirtualSpacer"
                  style={{ height: terminalWindow.endPaddingPx }}
                />
              </>
            )}
          </div>
        )}
      </section>
    </div>
  );
}

function analyzerFrameRowSearchText(row: AnalyzerFrameListRow) {
  const { analyzer, frame, frameNumber } = row;
  const cacheKey = `${analyzer.id}\u0000${analyzer.name}\u0000${analyzer.displayRadix}\u0000${frameNumber}`;
  const cachedFrame = ANALYZER_FRAME_ROW_SEARCH_TEXT_CACHE.get(frame);
  const cached = cachedFrame?.get(cacheKey);
  if (cached) return cached;
  let text = `${analyzer.name} ${frameNumber} ${frame.frame_type} ${formatAnalyzerFrameLabel(analyzer, frame)}`;
  for (const value of frame.channel_values) {
    text += ` ${value.role} ${formatAnalyzerChannelValue(analyzer, value)}`;
  }
  const normalized = text.toLowerCase();
  if (cachedFrame) cachedFrame.set(cacheKey, normalized);
  else ANALYZER_FRAME_ROW_SEARCH_TEXT_CACHE.set(frame, new Map([[cacheKey, normalized]]));
  return normalized;
}

function AnalyzerProgressRing({ value }: { value: number }) {
  const radius = 5;
  const circumference = 2 * Math.PI * radius;
  const progress = Math.max(0, Math.min(100, value));
  return (
    <svg aria-hidden="true" className="analyzerProgressRing" viewBox="0 0 12 12">
      <circle className="analyzerProgressRingTrack" cx="6" cy="6" r={radius} />
      <circle
        className="analyzerProgressRingValue"
        cx="6"
        cy="6"
        r={radius}
        style={{
          strokeDasharray: circumference,
          strokeDashoffset: circumference * (1 - progress / 100),
        }}
      />
    </svg>
  );
}

function AnalyzerSelectionPopover({
  anchorRect,
  choices,
  onClose,
  onSelect,
}: {
  anchorRect: DOMRect;
  choices: AnalyzerLibraryChoice[];
  onClose: () => void;
  onSelect: (choice: AnalyzerLibraryChoice) => void;
}) {
  const width = 432;
  const height = Math.min(460, Math.max(260, typeof window === "undefined" ? 460 : window.innerHeight - 86));
  const position = clampFixedPopoverRect(anchorRect, width, height, { align: "end", gap: 8 });
  return createPortal(
    <div className="analyzerFloatingLayer" onPointerDown={onClose} role="presentation">
      <div
        className="analyzerSelectionPopover"
        onPointerDown={(event) => event.stopPropagation()}
        role="presentation"
        style={{ ...position, width }}
      >
        <AnalyzerLibraryMenu choices={choices} onSelect={onSelect} />
      </div>
    </div>,
    document.body,
  );
}

function AnalyzerItemMenu({
  analyzer,
  anchorRect,
  canMoveDown,
  canMoveUp,
  canRestart,
  editDisabledReason,
  canExport = Math.max(analyzer.decodedFrameCount, analyzer.decodedFrames.length) > 0,
  onClose,
  onDelete,
  onEdit,
  onExport,
  onMove,
  onRestart,
  onUpdate,
}: {
  analyzer: UiAnalyzerInstance;
  anchorRect: DOMRect;
  canMoveDown: boolean;
  canMoveUp: boolean;
  canRestart: boolean;
  editDisabledReason?: string;
  canExport?: boolean;
  onClose: () => void;
  onDelete: () => void;
  onEdit: () => void;
  onExport: (format: "csv" | "txt") => void;
  onMove: (direction: -1 | 1) => void;
  onRestart: () => void;
  onUpdate: (updater: (analyzer: UiAnalyzerInstance) => UiAnalyzerInstance) => void;
}) {
  const { t: analyzerT } = useTranslation("analyzers");
  const width = 238;
  const position = clampFixedPopoverRect(anchorRect, width, 500, { align: "end", gap: 4 });
  const runAction = (action: () => void) => {
    onClose();
    action();
  };
  const restartTitle = analyzerCanRunDecoder(analyzer)
    ? analyzerT("restartAnalyzer")
    : analyzerT("restartUnavailable");

  return createPortal(
    <div className="analyzerFloatingLayer" onPointerDown={onClose} role="presentation">
      <div
        className="activeAnalyzerMenu saleaeContextMenu"
        onPointerDown={(event) => event.stopPropagation()}
        role="menu"
        style={{ ...position, width }}
      >
        <button disabled={Boolean(editDisabledReason)} title={editDisabledReason} onClick={() => runAction(onEdit)} role="menuitem" type="button">
          <Settings2 size={13} />
          <span>{analyzerT("settingsEllipsis")}</span>
        </button>
        <div className="analyzerMenuColorBlock" role="group" aria-label={analyzerT("selectColor")}>
          <span>{analyzerT("selectColor")}</span>
          <div className="analyzerMenuColorGrid">
            {SALEAE_ANALYZER_COLORS.map((color) => (
              <button
                aria-label={analyzerT("colorSwatch", { color })}
                className={color.toLowerCase() === analyzer.color.toLowerCase() ? "selected" : ""}
                key={color}
                disabled={Boolean(editDisabledReason)}
                onClick={() => runAction(() => onUpdate((item) => ({ ...item, color })))}
                style={{ "--swatch-color": color } as CSSProperties}
                type="button"
              >
                {color.toLowerCase() === analyzer.color.toLowerCase() && <Check size={11} />}
              </button>
            ))}
          </div>
        </div>
        <button
          disabled={!canRestart || Boolean(editDisabledReason)}
          onClick={() => runAction(onRestart)}
          role="menuitem"
          title={canRestart ? "Restart analyzer" : restartTitle}
          type="button"
        >
          <RefreshCw size={13} />
          <span>{analyzerT("restart")}</span>
        </button>
        <button disabled={!canMoveUp || Boolean(editDisabledReason)} onClick={() => runAction(() => onMove(-1))} role="menuitem" type="button">
          <ChevronUp size={13} />
          <span>{analyzerT("moveUp")}</span>
        </button>
        <button disabled={!canMoveDown || Boolean(editDisabledReason)} onClick={() => runAction(() => onMove(1))} role="menuitem" type="button">
          <ChevronDown size={13} />
          <span>{analyzerT("moveDown")}</span>
        </button>
        <div className="analyzerMenuDivider" role="separator" />
        <button
          aria-checked={analyzer.streamToTerminal}
          disabled={Boolean(editDisabledReason)}
          onClick={() => runAction(() => onUpdate((item) => ({ ...item, streamToTerminal: !item.streamToTerminal })))}
          role="menuitemcheckbox"
          type="button"
        >
          <span className="analyzerMenuCheck">{analyzer.streamToTerminal && <Check size={12} />}</span>
          <span>{analyzerT("streamToTerminal")}</span>
        </button>
        <button
          aria-checked={analyzer.showInDataTable}
          disabled={Boolean(editDisabledReason)}
          onClick={() => runAction(() => onUpdate((item) => ({ ...item, showInDataTable: !item.showInDataTable })))}
          role="menuitemcheckbox"
          type="button"
        >
          <span className="analyzerMenuCheck">{analyzer.showInDataTable && <Check size={12} />}</span>
          <span>{analyzerT("showInDataTable")}</span>
        </button>
        <div className="analyzerMenuDivider" role="separator" />
        {DISPLAY_RADIX_OPTIONS.map((radix) => (
          <button
            aria-checked={analyzer.displayRadix === radix}
            disabled={Boolean(editDisabledReason)}
            key={radix}
            onClick={() => runAction(() => onUpdate((item) => ({ ...item, displayRadix: normalizeAnalyzerDisplayRadix(radix) })))}
            role="menuitemradio"
            type="button"
          >
            <span className="analyzerMenuCheck">{analyzer.displayRadix === radix && <Check size={12} />}</span>
            <span>{analyzerT(`radix${radix}`)}</span>
          </button>
        ))}
        <div className="analyzerMenuDivider" role="separator" />
        <button
          disabled={!canExport}
          onClick={() => runAction(() => onExport("csv"))}
          role="menuitem"
          title={canExport ? analyzerT("exportCsvHint") : analyzerT("noFramesToExport")}
          type="button"
        >
          <FileDown size={13} />
          <span>{analyzerT("exportCsv")}</span>
        </button>
        <button
          disabled={!canExport}
          onClick={() => runAction(() => onExport("txt"))}
          role="menuitem"
          title={canExport ? analyzerT("exportTxtHint") : analyzerT("noFramesToExport")}
          type="button"
        >
          <FileDown size={13} />
          <span>{analyzerT("exportTxt")}</span>
        </button>
        <div className="analyzerMenuDivider" role="separator" />
        <button className="danger" disabled={Boolean(editDisabledReason)} onClick={() => runAction(onDelete)} role="menuitem" type="button">
          <Trash2 size={13} />
          <span>{analyzerT("delete")}</span>
        </button>
      </div>
    </div>,
    document.body,
  );
}

function analyzerPhysicalChannelSummary(analyzer: UiAnalyzerInstance, t: TFunction) {
  const channels = analyzerChannelIndexes(analyzer);
  if (channels.length === 0) return t("channelSummaryCatalog");
  if (channels.length === 1) return `D${channels[0]}`;
  return t("channelSummaryCount", { count: channels.length });
}

function formatAnalyzerFrameLabel(analyzer: UiAnalyzerInstance, frame: DecodedFrame) {
  return formatAnalyzerText(frame.label, analyzer.displayRadix, frame.value);
}

function analyzerExportText(
  analyzer: UiAnalyzerInstance,
  sampleRateHz: number,
  format: "csv" | "txt",
) {
  const roles: string[] = [];
  analyzer.decodedFrames.forEach((frame) => {
    frame.channel_values.forEach((value) => {
      if (!roles.includes(value.role)) roles.push(value.role);
    });
  });
  const headers = ["Frame", "Type", "Start", "Duration", "Label", ...roles];
  const rows = analyzer.decodedFrames
    .slice()
    .sort((left, right) => left.start_sample - right.start_sample || left.frame_id - right.frame_id)
    .map((frame, framePosition) => [
      (framePosition + 1).toString(),
      frame.frame_type,
      formatSeconds(frame.start_sample / Math.max(1, sampleRateHz)),
      formatSeconds((frame.end_sample - frame.start_sample) / Math.max(1, sampleRateHz)),
      formatAnalyzerFrameLabel(analyzer, frame),
      ...roles.map((role) => formatAnalyzerTableRoleValue(analyzer, frame, role)),
    ]);
  const delimiter = format === "csv" ? "," : "\t";
  const escapeCell = format === "csv" ? csvCell : txtCell;
  return [headers, ...rows].map((row) => row.map(escapeCell).join(delimiter)).join("\n");
}

function csvCell(value: string) {
  return /[",\n\r]/.test(value) ? `"${value.replace(/"/g, "\"\"")}"` : value;
}

function txtCell(value: string) {
  return value.replace(/\r?\n/g, " ");
}

function safeExportFileName(value: string) {
  return value.replace(/[<>:"/\\|?*\x00-\x1f]+/g, "_").trim() || "analyzer";
}

function AnalyzerTriggerView({ onUpdateSession, session }: {
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  session: UiSession;
}) {
  return <ProtocolTriggerPanel state={session.analyzerTrigger} analyzers={session.analyzers}
    settings={settingsFromDeviceSettings(session, session.selectedDevice)} desktop={hasWorkbenchRuntime()}
    disabled={session.busy || session.readOnly}
    onChange={(patch) => onUpdateSession((current) => ({
      ...current, analyzerTrigger: { ...current.analyzerTrigger, ...patch },
    }))} />;
}

function CursorsPanel({
  onUpdateSession,
  sampleRateHz,
  session,
}: {
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  sampleRateHz: number;
  session: UiSession;
}) {
  const { t: measureT } = useTranslation("measurements");
  const cursor = session.cursorState;
  const deltaSamples = Math.abs(cursor.x2Sample - cursor.x1Sample);
  const deltaSeconds = deltaSamples / Math.max(1, sampleRateHz);
  const frequency = deltaSeconds > 0 ? 1 / deltaSeconds : 0;
  const channelCount = session.summary?.metadata.channel_count ?? session.settings.channel_count;
  const rows = [
    ["x1", formatSeconds(cursor.x1Sample / Math.max(1, sampleRateHz)), ""],
    ["x2", formatSeconds(cursor.x2Sample / Math.max(1, sampleRateHz)), ""],
    ["Δx", formatSeconds(deltaSeconds), ""],
    ["1/Δx", frequency > 0 ? formatRate(frequency) : "-", ""],
    ["y1", cursor.visible ? measureT("digital") : "-", `D${cursor.y1Channel}`],
    ["y2", cursor.visible ? measureT("digital") : "-", `D${cursor.y2Channel}`],
    ["Δy", cursor.visible ? measureT("oneState") : "-", ""],
  ];

  function updateCursor(patch: Partial<UiCursorState>) {
    onUpdateSession((current) => ({
      ...current,
      cursorState: { ...current.cursorState, ...patch },
    }));
  }

  function copyRows() {
    const content = rows.map((row) => row.filter(Boolean).join("\t")).join("\n");
    void navigator.clipboard?.writeText(content);
  }

  return (
    <div className="cursorsSettingsPanel">
      <section className="deviceSettingsBlock compact">
        <div className="deviceSettingsBlockTitle">
          <span>{measureT("cursors")}</span>
          <button className="deviceSettingsSmallButton" onClick={copyRows} type="button">
            <Copy size={12} />
            {measureT("copy")}
          </button>
        </div>
        <label className="toggle-field panel-toggle">
          <input
            checked={cursor.visible}
            onChange={(event) => updateCursor({ visible: event.target.checked })}
            type="checkbox"
          />
          {measureT("cursorsOn")}
        </label>
      </section>

      <table className="cursorsTable">
        <tbody>
          {rows.map(([label, value, channel]) => (
            <tr className={!cursor.visible ? "hiddenCursorRow" : ""} key={label}>
              <th>{label}</th>
              <td>{value}</td>
              <td>{channel}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <section className="deviceSettingsBlock compact">
        <div className="deviceSettingsBlockTitle">
          <span>{measureT("yCursorChannels")}</span>
        </div>
        <div className="twoColumnFields">
          <label className="stack-field">
            <span>y1</span>
            <select
              value={cursor.y1Channel}
              onChange={(event) => updateCursor({ y1Channel: Number(event.target.value) })}
            >
              {Array.from({ length: channelCount }, (_, index) => (
                <option key={index} value={index}>
                  D{index}
                </option>
              ))}
            </select>
          </label>
          <label className="stack-field">
            <span>y2</span>
            <select
              value={cursor.y2Channel}
              onChange={(event) => updateCursor({ y2Channel: Number(event.target.value) })}
            >
              {Array.from({ length: channelCount }, (_, index) => (
                <option key={index} value={index}>
                  D{index}
                </option>
              ))}
            </select>
          </label>
        </div>
      </section>
    </div>
  );
}

function MeasurementsPanel({
  onAdd,
  addDisabledReason,
  extensionsDisabledReason,
  onOpenExtensions,
  onUpdateSession,
  onViewportChange,
  session,
}: {
  onAdd: () => void;
  addDisabledReason?: string;
  extensionsDisabledReason?: string;
  onOpenExtensions: () => void;
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  onViewportChange: (start: number, samples: number) => void;
  session: UiSession;
}) {
  const { t: measureT } = useTranslation("measurements");
  const [addOpen, setAddOpen] = useState(false);
  const [openMenuFor, setOpenMenuFor] = useState<string | null>(null);
  const sampleRateHz = session.summary?.metadata.sample_rate_hz ?? session.settings.sample_rate_hz;
  const canAdd = Boolean(session.summary) && !session.busy && !addDisabledReason;

  function updateRange(id: string, patch: Partial<UiRangeMeasurement>) {
    onUpdateSession((current) => ({
      ...current,
      rangeMeasurements: current.rangeMeasurements.map((range) =>
        range.id === id ? { ...range, ...patch } : range,
      ),
    }));
  }

  function selectRange(id: string) {
    onUpdateSession((current) => ({
      ...current,
      rangeMeasurements: current.rangeMeasurements.map((range) => ({
        ...range,
        selected: range.id === id,
        showTooltip: range.id === id,
      })),
    }));
  }

  function deleteRange(id: string) {
    onUpdateSession((current) => ({
      ...current,
      rangeMeasurements: current.rangeMeasurements.filter((range) => {
        const target = current.rangeMeasurements.find((item) => item.id === id);
        return target?.selected ? !range.selected : range.id !== id;
      }),
    }));
  }

  function deleteAll() {
    onUpdateSession((current) => ({ ...current, rangeMeasurements: [] }));
  }

  function goToRange(range: UiRangeMeasurement, zoom = false) {
    const span = Math.max(1, range.endSample - range.startSample);
    // The React store is frozen while the frame loop owns the viewport, so the
    // kept span has to come from the authoritative frame state; otherwise the
    // jump returns at a stale scale instead of where the region sits.
    const currentSamples = readFrameState(session.id)?.view.samples ?? session.viewportSamples;
    const padding = zoom ? Math.round(span * 0.08) : Math.round(currentSamples * 0.5);
    const start = Math.max(0, range.startSample - padding);
    const samples = zoom ? span + padding * 2 : currentSamples;
    onViewportChange(start, samples);
    selectRange(range.id);
  }

  function copyRange(range: UiRangeMeasurement) {
    void navigator.clipboard?.writeText(
      copyRangeMeasurementValues({
        channelIndex: range.channelIndex,
        measurementIds: ensureRangeMeasurementIds(range.measurements),
        name: range.name,
        note: range.note,
        stats: range.measurementStats,
      }),
    );
  }

  function addRangeFromMenu() {
    setAddOpen(false);
    onAdd();
  }

  return (
    <div className="measurementsSidebarPanel">
      <div className="sidebarTitleRow">
        <div className="sidebarTitleText">{measureT("measurements")}</div>
        <div className="measurementAddMenu">
          <button
            className="sidebarCircleButton"
            data-help-tooltip={measureT("addMeasurementHint")}
            disabled={!canAdd}
            onClick={() => setAddOpen((open) => !open)}
            title={addDisabledReason ?? measureT(canAdd ? "addMeasurement" : "addDisabled")}
            type="button"
          >
            <Plus size={13} />
          </button>
          {addOpen && (
            <div className="measurementAddPopover">
              <button className="popover-row" onClick={addRangeFromMenu} type="button">
                <span>{measureT("addMeasurement")}</span>
                <small>{measureT("shortcutCmdCtrlG")}</small>
              </button>
            </div>
          )}
        </div>
      </div>

      {session.rangeMeasurements.length === 0 ? (
        <div className="emptyMeasurementState">
          <img alt="" draggable={false} src={emptyMeasurementArt} />
          <span>{measureT("emptyMeasurements")}</span>
        </div>
      ) : (
        <div className="rangeMeasurementList">
          {session.rangeMeasurements.map((range) => {
            const stats = range.measurementStats;
            const measurementIds = ensureRangeMeasurementIds(range.measurements);
            const displayedMeasurements = measurementIds.flatMap((id) => {
              const definition = rangeMeasurementDefinition(id);
              if (!definition) return [];
              return [{ definition, formatted: formatRangeMeasurementValue(id, stats) }];
            });
            return (
              <section
                className="rangeMeasurementItem"
                key={range.id}
                onClick={() => selectRange(range.id)}
                onDoubleClick={() => goToRange(range)}
                style={{ "--range-color": range.color } as CSSProperties}
              >
                <button
                  className={`rangeExpandButton ${range.expanded ? "expanded" : ""}`}
                  onClick={(event) => {
                    event.stopPropagation();
                    updateRange(range.id, { expanded: !range.expanded });
                  }}
                  title={range.expanded ? measureT("collapse") : measureT("expand")}
                  type="button"
                >
                  <SaleaeIcon name="arrowHead" size={6} />
                </button>
                <span className="rangeColorSwatch" />
                <div className="rangeLabelContainer" title={range.name}>
                  <input
                    aria-label={measureT("rangeName")}
                    onChange={(event) => updateRange(range.id, { name: event.target.value })}
                    onClick={(event) => event.stopPropagation()}
                    style={{ width: `${Math.min(14, Math.max(2, range.name.length + 1))}ch` }}
                    value={range.name}
                  />
                  <span className="rangeDirectionArrow"><SaleaeIcon name="arrow" /></span>
                </div>
                <div className="rangeValueContainer">
                  <strong className="rangeDeltaValue">Δ{formatDeltaTime(stats, sampleRateHz)}</strong>
                </div>
                <div className="rangeCommentContainer">
                  <RangeCommentBubble note={range.note} />
                </div>
                <div className="rangeMeasurementActions">
                  <button
                    className="rangeGotoButton"
                    onClick={(event) => {
                      event.stopPropagation();
                      goToRange(range);
                    }}
                    title={measureT("gotoRangeHint")}
                    type="button"
                  >
                    <SaleaeIcon name="goto" size={10} />
                  </button>
                  <button
                    className="rangeMenuButton"
                    onClick={(event) => {
                      event.stopPropagation();
                      setOpenMenuFor((current) => (current === range.id ? null : range.id));
                    }}
                    title={measureT("more")}
                    type="button"
                  >
                    <SaleaeIcon name="verticalThreeDots" size={14} />
                  </button>
                  {openMenuFor === range.id && (
                    <div className="rangeItemMenu" onClick={(event) => event.stopPropagation()}>
                      <button className="purple" disabled={Boolean(extensionsDisabledReason)} title={extensionsDisabledReason} onClick={onOpenExtensions} type="button">
                        {measureT("findMoreMeasurements")}
                      </button>
                      <button onClick={() => goToRange(range)} type="button">
                        {measureT("goToRange")}
                      </button>
                      <button onClick={() => goToRange(range, true)} type="button">
                        {measureT("zoomOnRange")}
                      </button>
                      <button onClick={() => copyRange(range)} type="button">
                        {measureT("copy")}
                      </button>
                      <button onClick={() => deleteRange(range.id)} type="button">
                        {range.selected ? measureT("deleteSelected") : measureT("delete")}
                      </button>
                      <button onClick={deleteAll} type="button">
                        {measureT("deleteAll")}
                      </button>
                    </div>
                  )}
                </div>
                {range.expanded &&
                  displayedMeasurements.map(({ definition, formatted }) => (
                    <Fragment key={definition.id}>
                      <span
                        aria-label={definition.label}
                        className="rangeSidebarMetricLabel"
                        dangerouslySetInnerHTML={{ __html: definition.labelHtml }}
                        title={definition.label}
                      />
                      <span className="rangeSidebarMetricValue" title={formatted.fullValue}>
                        {range.measurementStatsBusy && !stats ? "..." : formatted.value}
                      </span>
                    </Fragment>
                  ))}
              </section>
            );
          })}
        </div>
      )}
    </div>
  );
}

function RangeCommentBubble({ note }: { note: string }) {
  if (!note) return null;
  return (
    <div className="rangeCommentBubble" title={note}>
      <div>{note}</div>
    </div>
  );
}

function MetricCell({ label, value }: { label: string; value: string }) {
  return (
    <div className="metricCell">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}

function LegacyTimingMarkersPanel({
  onUpdateSession,
  session,
}: {
  onUpdateSession: (updater: (session: UiSession) => UiSession) => void;
  session: UiSession;
}) {
  const { t: measureT } = useTranslation("measurements");
  const [addOpen, setAddOpen] = useState(false);
  const sampleRateHz = session.summary?.metadata.sample_rate_hz ?? session.settings.sample_rate_hz;

  function addMarker(type: "pair" | "single") {
    onUpdateSession((current) => ({
      ...current,
      timingMarkers: [
        ...current.timingMarkers.map((marker) => ({ ...marker, selected: false })),
        createTimingMarker(current, type),
      ],
    }));
    setAddOpen(false);
  }

  function updateMarker(id: string, patch: Partial<UiTimingMarker>) {
    onUpdateSession((current) => ({
      ...current,
      timingMarkers: current.timingMarkers.map((marker) =>
        marker.id === id ? { ...marker, ...patch } : marker,
      ),
    }));
  }

  function selectMarker(id: string) {
    onUpdateSession((current) => ({
      ...current,
      timingMarkers: current.timingMarkers.map((marker) => ({ ...marker, selected: marker.id === id })),
    }));
  }

  function deleteMarker(id: string) {
    onUpdateSession((current) => ({
      ...current,
      timingMarkers: current.timingMarkers.filter((marker) => marker.id !== id),
    }));
  }

  return (
    <div className="timingMarkersSidebarPanel">
      <div className="sidebarTitleRow">
        <div className="sidebarTitleText">{measureT("timingMarkers")}</div>
        <div className="markerAddMenu">
          <button className={`sidebarCircleButton ${addOpen ? "active" : ""}`} onClick={() => setAddOpen((open) => !open)} type="button">
            <Plus size={13} />
          </button>
          {addOpen && (
            <div className="markerAddPopover">
              <button onClick={() => addMarker("pair")} type="button">
                <span>{measureT("markerPair")}</span>
                <small>{measureT("shortcutCmdCtrlT")}</small>
              </button>
              <button onClick={() => addMarker("single")} type="button">
                <span>{measureT("addSingleMarker")}</span>
                <small>{measureT("shortcutShiftCmdCtrlT")}</small>
              </button>
            </div>
          )}
        </div>
      </div>

      {session.timingMarkers.length === 0 ? (
        <div className="emptyMeasurementState">
          <Clock3 size={24} />
          <span>{measureT("emptyTimingMarkers")}</span>
        </div>
      ) : (
        <div className="timingMarkerList">
          {session.timingMarkers.map((marker) => {
            const duration =
              marker.type === "pair" && marker.endSample !== undefined
                ? formatSeconds(Math.abs(marker.endSample - marker.sample) / Math.max(1, sampleRateHz))
                : formatSeconds(marker.sample / Math.max(1, sampleRateHz));
            return (
              <section
                className={`timingMarkerItem ${marker.selected ? "selected" : ""}`}
                key={marker.id}
                onClick={() => selectMarker(marker.id)}
              >
                <div className="rangeMeasurementHeader">
                  <span className={`markerTypeBadge ${marker.type}`}>{marker.type === "pair" ? "A" : "T"}</span>
                  <input
                    aria-label={measureT("markerName")}
                    onChange={(event) => updateMarker(marker.id, { label: event.target.value })}
                    value={marker.label}
                  />
                  <div className="rangeMeasurementActions">
                    <button
                      onClick={() => {
                        onUpdateSession((current) => ({
                          ...current,
                          timingMarkers: current.timingMarkers.map((item) => ({ ...item, selected: item.id === marker.id })),
                          viewportStart: Math.max(0, marker.sample - Math.round(current.viewportSamples / 2)),
                        }));
                      }}
                      title={measureT("goToMarker")}
                      type="button"
                    >
                      <Search size={12} />
                    </button>
                    <button
                      onClick={() => {
                        const span = marker.type === "pair" && marker.endSample ? Math.abs(marker.endSample - marker.sample) : session.viewportSamples;
                        onUpdateSession((current) => ({
                          ...current,
                          timingMarkers: current.timingMarkers.map((item) => ({ ...item, selected: item.id === marker.id })),
                          viewportStart: Math.max(0, marker.sample - Math.round(span * 0.1)),
                          viewportSamples: Math.round(Math.max(128, span * 1.2)),
                        }));
                      }}
                      title={measureT("zoom")}
                      type="button"
                    >
                      <Maximize2 size={12} />
                    </button>
                    <button onClick={() => deleteMarker(marker.id)} title={measureT("delete")} type="button">
                      <Trash2 size={12} />
                    </button>
                  </div>
                </div>
                <div className="markerSummary">
                  <MetricCell
                    label={marker.type === "pair" ? measureT("delta") : measureT("time")}
                    value={duration}
                  />
                  <MetricCell label={measureT("sample")} value={formatSamples(marker.sample)} />
                </div>
                <textarea
                  className="rangeNote"
                  onChange={(event) => updateMarker(marker.id, { note: event.target.value })}
                  placeholder={measureT("addNote")}
                  value={marker.note}
                />
              </section>
            );
          })}
          <button
            className="panel-action"
            onClick={() => onUpdateSession((current) => ({ ...current, timingMarkers: [] }))}
            type="button"
          >
            <Trash2 size={15} />
            {measureT("deleteAll")}
          </button>
        </div>
      )}
    </div>
  );
}
