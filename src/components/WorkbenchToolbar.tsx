import { Maximize2, ZoomIn, ZoomOut } from "lucide-react";
import { forwardRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

interface WorkbenchToolbarProps {
  children: ReactNode;
  hasCapture: boolean;
  overlay?: ReactNode;
  onZoomIn: () => void;
  onZoomOut: () => void;
  onFit: () => void;
}

export const WorkbenchToolbar = forwardRef<HTMLDivElement, WorkbenchToolbarProps>(
  function WorkbenchToolbar({ children, hasCapture, overlay, onZoomIn, onZoomOut, onFit }, ref) {
    const { t } = useTranslation("toolbar");
    return (
      <div className="saleaeToolbarWrapper" ref={ref} role="toolbar" aria-label={t("captureTools")}>
        <div className="saleaeToolbar">{children}</div>
        {overlay}
        <div className="saleaeToolbarAux" role="group" aria-label={t("viewTools")}>
          <ToolbarIconButton title={t("zoomIn")} disabled={!hasCapture} onClick={onZoomIn}>
            <ZoomIn size={14} aria-hidden="true" />
          </ToolbarIconButton>
          <ToolbarIconButton title={t("zoomOut")} disabled={!hasCapture} onClick={onZoomOut}>
            <ZoomOut size={14} aria-hidden="true" />
          </ToolbarIconButton>
          <ToolbarIconButton title={t("fitCapture")} disabled={!hasCapture} onClick={onFit}>
            <Maximize2 size={14} aria-hidden="true" />
          </ToolbarIconButton>
        </div>
      </div>
    );
  },
);

interface ActionProps {
  disabled?: boolean;
  onClick: () => void;
  title: string;
}

export interface ToolbarButtonProps extends ActionProps {
  children: ReactNode;
  className?: string;
  isActive?: boolean;
}

export function ToolbarButton({ children, className = "", disabled, isActive, title, onClick }: ToolbarButtonProps) {
  return (
    <button
      className={`saleaeToolbarItem saleaeToolbarButton ${isActive ? "active" : ""} ${className}`}
      aria-label={title}
      aria-pressed={isActive}
      disabled={disabled}
      title={title}
      onClick={onClick}
      type="button"
    >
      {children}
    </button>
  );
}

function ToolbarIconButton({ children, disabled, title, onClick }: ActionProps & { children: ReactNode }) {
  return (
    <button className="saleaeAuxButton" disabled={disabled} aria-label={title} title={title} onClick={onClick} type="button">
      {children}
    </button>
  );
}

export function CaptureToolbarButton({ recording = false, warning = false, ...action }: ActionProps & {
  recording?: boolean;
  warning?: boolean;
}) {
  return (
    <div className="saleaeCaptureButtons">
      <ToolbarButton {...action} className="saleaeCaptureButton" isActive={recording}>
        {recording ? (
          <svg width="14" height="14" viewBox="0 0 14 14" fill="none" aria-hidden="true">
            <rect width="14" height="14" rx="1" fill="currentColor" />
          </svg>
        ) : (
          <svg width="16" height="18" viewBox="0 0 16 18" fill="none" aria-hidden="true">
            <path d="M14.45 8.128a1 1 0 0 1 0 1.744l-12.96 7.29A1 1 0 0 1 0 16.29V1.71A1 1 0 0 1 1.49.838l12.96 7.29z" fill="currentColor" />
          </svg>
        )}
        {warning && <span className="saleaeCaptureErrorBadge" aria-hidden="true" />}
      </ToolbarButton>
    </div>
  );
}
