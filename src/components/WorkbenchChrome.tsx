import { Activity } from "lucide-react";
import type { CSSProperties, ReactNode } from "react";

export function WorkbenchWindowBar({
  badge,
  status,
  children,
}: {
  badge?: string;
  status?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <header className="logic-windowbar">
      <div className="product-mark">
        <Activity size={15} aria-hidden="true" />
        <span>SigPilot</span>
        {badge && <span className="workbenchBadge">{badge}</span>}
      </div>
      <div className="window-status">{status}</div>
      <div className="window-actions">{children}</div>
    </header>
  );
}

export function SaleaeSidebarIcon({ iconUrl }: { iconUrl: string }) {
  return (
    <span
      aria-hidden="true"
      className="saleaeSidebarIcon"
      style={{ "--sidebar-icon-url": `url(${iconUrl})` } as CSSProperties}
    />
  );
}

export function WorkbenchRailButton({
  title,
  tooltip = title,
  selected,
  selectable = true,
  className = "",
  onClick,
  children,
}: {
  title: string;
  tooltip?: string;
  selected: boolean;
  selectable?: boolean;
  className?: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      className={`singleSwitcher ${selectable ? "selectableSwitcher" : "disabledSwitcher"} ${selected ? "selectedSwitcher" : ""} ${className}`}
      aria-disabled={!selectable}
      aria-label={title}
      aria-pressed={selected}
      data-help-tooltip={tooltip}
      data-help-tooltip-at="left"
      onClick={selectable ? onClick : undefined}
      type="button"
    >
      {children}
    </button>
  );
}

export function DigitalChannelLabel({
  index,
  label,
  isTrigger = false,
  children,
}: {
  index: number;
  label: ReactNode;
  isTrigger?: boolean;
  children?: ReactNode;
}) {
  return (
    <>
      <span className="channelHeader digital small focusable">
        <span className="channelNumber">{index}</span>
      </span>
      <span className="channelText">
        {label}
        <small>
          D{index}
          {isTrigger ? " - trigger" : ""}
        </small>
        {children}
      </span>
    </>
  );
}
