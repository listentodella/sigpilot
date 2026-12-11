import { ChevronDown, ChevronUp } from "lucide-react";
import { ReactNode, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  AnalyzerCommands,
  CommandPayload,
  MarkerCommands,
  MeasurementCommands,
  UiCommand,
} from "../lib/sidebar";
import { analyzerCatalogChoiceKey } from "../lib/analyzers";
import { CaptureMemoryUsage } from "../lib/api";
import { AnalyzerLibraryChoice, AnalyzerLibraryMenu } from "./AnalyzerLibraryMenu";
import { MemoryBufferControl } from "./MemoryBufferControl";
import { CaptureToolbarButton, ToolbarButton, WorkbenchToolbar, type ToolbarButtonProps } from "./WorkbenchToolbar";

type MenuName = "analyzers" | "markers" | null;

interface LogicToolbarProps {
  busy: boolean;
  captureDisabledReason?: string;
  editDisabledReason?: string;
  hasCapture: boolean;
  memoryUsage: CaptureMemoryUsage | null;
  readOnly: boolean;
  onStart: () => void;
  onStop: () => void;
  onCommand: (command: UiCommand, payload?: CommandPayload) => void;
  availableAnalyzers: AnalyzerLibraryChoice[];
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFit: () => void;
}

export function LogicToolbar({
  busy,
  captureDisabledReason,
  editDisabledReason,
  hasCapture,
  memoryUsage,
  readOnly,
  availableAnalyzers,
  onStart,
  onStop,
  onCommand,
  onZoomIn,
  onZoomOut,
  onFit,
}: LogicToolbarProps) {
  const [openMenu, setOpenMenu] = useState<MenuName>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const { t } = useTranslation("toolbar");

  useEffect(() => {
    function handlePointerDown(event: PointerEvent) {
      if (!rootRef.current?.contains(event.target as Node)) {
        setOpenMenu(null);
      }
    }

    document.addEventListener("pointerdown", handlePointerDown);
    return () => document.removeEventListener("pointerdown", handlePointerDown);
  }, []);

  const captureTooltip = captureDisabledReason ?? (busy
    ? t("stop")
    : readOnly
      ? t("readOnlyCaptureHint")
      : t("start"));

  return (
    <WorkbenchToolbar
      ref={rootRef}
      hasCapture={hasCapture}
      onZoomIn={onZoomIn}
      onZoomOut={onZoomOut}
      onFit={onFit}
      overlay={<MemoryBufferControl busy={busy} memoryUsage={memoryUsage} />}
    >
      <CaptureToolbarButton
        disabled={Boolean(captureDisabledReason) || (!busy && readOnly)}
        recording={busy}
        title={captureTooltip}
        onClick={busy ? onStop : onStart}
        warning={Boolean(captureDisabledReason) || (!busy && readOnly)}
      />

      <PopoverButton
        isActive={openMenu === "analyzers"}
        disabled={Boolean(editDisabledReason)}
        title={editDisabledReason ?? t("addAnalyzer")}
        onClick={() => setOpenMenu((current) => (current === "analyzers" ? null : "analyzers"))}
      >
        <AnalyzersIcon />
        {openMenu === "analyzers" ? <ChevronUp size={10} strokeWidth={2} /> : <ChevronDown size={10} strokeWidth={2} />}
      </PopoverButton>
      {openMenu === "analyzers" && !editDisabledReason && (
        <ToolbarMenu className="analyzerMenu">
          <AnalyzerLibraryMenu
            choices={availableAnalyzers}
            onSelect={(choice) => {
              setOpenMenu(null);
              onCommand(AnalyzerCommands.AddAnalyzer, {
                analyzerBackend: choice.backend,
                analyzerCatalogId: choice.catalogItem?.id ?? undefined,
                analyzerKey: analyzerCatalogChoiceKey(choice),
                analyzerName: choice.name,
              });
            }}
          />
        </ToolbarMenu>
      )}

      <ToolbarButton
        disabled={busy || !hasCapture}
        title={
          busy || !hasCapture ? t("rangeMeasurementDisabled") : t("addRangeMeasurement")
        }
        onClick={() => onCommand(MeasurementCommands.AddRange)}
      >
        <RangeMeasurementIcon />
      </ToolbarButton>

      <PopoverButton
        isActive={openMenu === "markers"}
        disabled={Boolean(editDisabledReason)}
        title={editDisabledReason ?? t("addTimingMarkers")}
        onClick={() => setOpenMenu((current) => (current === "markers" ? null : "markers"))}
      >
        <TimingMarkersIcon />
        {openMenu === "markers" ? <ChevronUp size={10} strokeWidth={2} /> : <ChevronDown size={10} strokeWidth={2} />}
      </PopoverButton>
      {openMenu === "markers" && !editDisabledReason && (
        <ToolbarMenu className="markerMenu">
          <button
            className="toolbarMenuItem"
            onClick={() => {
              setOpenMenu(null);
              onCommand(MarkerCommands.AddPair);
            }}
          >
            <span>{t("addMarkerPair")}</span>
            <small>A1 / A2</small>
          </button>
          <button
            className="toolbarMenuItem"
            onClick={() => {
              setOpenMenu(null);
              onCommand(MarkerCommands.AddMarker);
            }}
          >
            <span>{t("addSingleMarker")}</span>
            <small>T1</small>
          </button>
        </ToolbarMenu>
      )}
    </WorkbenchToolbar>
  );
}

function PopoverButton(props: ToolbarButtonProps) {
  return <ToolbarButton {...props} className={`saleaeToggleButton ${props.className ?? ""}`} />;
}

function ToolbarMenu({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`toolbarMenu ${className}`}>{children}</div>;
}

function AnalyzersIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <g fill="currentColor">
        <path d="M9.668 4.017V12H8.047V4.017h1.62zM11.19 7.41v1.327H9.258V7.41h1.932zm.31-3.394v1.332H9.258V4.017H11.5zM7.092 4v8H5.538V5.886L4 6.473V5.19L6.92 4h.172z" />
      </g>
      <path
        d="M4.58 14 1.152 8 4.58 2h6.84l3.428 6-3.428 6H4.58z"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </svg>
  );
}

function RangeMeasurementIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <g fill="currentColor">
        <path d="M7.89 3.703h-.92v1.413h.92c.27 0 .502.044.695.133.193.084.34.22.44.408.104.185.156.43.156.734 0 .224-.048.423-.144.595-.093.172-.23.309-.412.409a1.346 1.346 0 0 1-.648.144c-.213 0-.41-.046-.59-.138a1.143 1.143 0 0 1-.424-.385 1.04 1.04 0 0 1-.15-.553H5c0 .44.085.822.255 1.142.17.317.396.58.677.788.282.204.597.356.944.457.348.1.697.15 1.049.15.436 0 .841-.056 1.216-.168.374-.117.7-.285.979-.505.278-.22.494-.491.648-.812A2.49 2.49 0 0 0 11 6.421c0-.345-.064-.657-.191-.938a1.94 1.94 0 0 0-.556-.715 2.455 2.455 0 0 0-.695-.387c.208-.1.393-.22.556-.359.24-.204.423-.437.55-.697a1.83 1.83 0 0 0 .197-.824c0-.545-.123-1.002-.37-1.37A2.238 2.238 0 0 0 9.458.288C9.02.096 8.508 0 7.925 0c-.506 0-.973.098-1.402.295a2.527 2.527 0 0 0-1.025.823c-.255.357-.382.78-.382 1.269h1.813c0-.193.05-.357.15-.493.1-.14.23-.247.388-.319.162-.076.332-.114.51-.114.247 0 .448.048.602.144a.865.865 0 0 1 .353.379c.078.16.116.343.116.547 0 .237-.042.443-.127.62a.876.876 0 0 1-.382.408c-.17.096-.386.144-.649.144z" />
        <path d="M2 8H0v8h2v-3h12v3h2V8h-2v3H2V8z" />
      </g>
    </svg>
  );
}

function TimingMarkersIcon() {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <g fill="currentColor">
        <path
          fillRule="evenodd"
          clipRule="evenodd"
          d="M1 0a1 1 0 0 0-1 1v15h2V9h8a1 1 0 0 0 1-1V1a1 1 0 0 0-1-1H1zm8 2H2v5h7V2z"
        />
        <path d="M5 12v-2h2v1h7V6h-2V4h3a1 1 0 0 1 1 1v11h-2v-3H6a1 1 0 0 1-1-1z" />
      </g>
    </svg>
  );
}
