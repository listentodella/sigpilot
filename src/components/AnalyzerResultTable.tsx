import type { CSSProperties } from "react";
import { useTranslation } from "react-i18next";
import type { DecodedChannelValue, DecodedFrame } from "../lib/api";
import { formatAnalyzerText, type UiAnalyzerInstance } from "../lib/analyzers";
import { formatSeconds } from "../lib/format";

export function analyzerResultTableLayout(columnCount: number) {
  return {
    gridTemplateColumns: `18px 24px 48px 75px 110px 80px${columnCount > 0 ? ` repeat(${columnCount}, minmax(75px, 1fr))` : ""}`,
    minWidth: 331 + columnCount * 75,
  };
}

export function AnalyzerResultHeader({ columns }: { columns: string[] }) {
  const { t } = useTranslation("analyzers");
  return (
    <div className="analyzerTableHeader" aria-hidden="true" style={analyzerResultTableLayout(columns.length)}>
      <span />
      <span />
      <span>#</span>
      <span>{t("type")}</span>
      <span>{t("start")}</span>
      <span>{t("duration")}</span>
      {columns.map((role) => <span key={role}>{role}</span>)}
    </div>
  );
}

export function AnalyzerResultRow({
  analyzer,
  columns,
  frame,
  frameIndex,
  frameNumber,
  onSelect,
  onGoTo,
  query,
  sampleRateHz,
  selected,
}: {
  analyzer: UiAnalyzerInstance;
  columns: string[];
  frame: DecodedFrame;
  frameIndex: number;
  frameNumber: number;
  onSelect: () => void;
  onGoTo: (zoom: boolean) => void;
  query: string;
  sampleRateHz: number;
  selected: boolean;
}) {
  const { t } = useTranslation("analyzers");
  return (
    <div
      className={`decode-row ${selected ? "selected" : ""}`}
      data-analyzer-frame={`${analyzer.id}:${frameIndex}`}
      onClick={onSelect}
      style={{ "--analyzer-color": analyzer.color, ...analyzerResultTableLayout(columns.length) } as CSSProperties}
    >
      <span className="decodeAnalyzerDot" title={analyzer.name} />
      <button
        aria-label={t("goToDataHint")}
        className="analyzerGoToButton"
        onClick={(event) => {
          event.stopPropagation();
          onGoTo(false);
        }}
        onDoubleClick={(event) => {
          event.stopPropagation();
          onGoTo(true);
        }}
        title={t("goToDataHint")}
        type="button"
      >
        <SaleaeGoToIcon />
      </button>
      <span className="analyzerFrameNumber">{frameNumber}</span>
      <span className="analyzerDataCell">
        <HighlightedAnalyzerText query={query} text={frame.frame_type} />
      </span>
      <span className="analyzerTimeCell">{formatSeconds(frame.start_sample / Math.max(1, sampleRateHz))}</span>
      <span className="analyzerTimeCell">
        {formatSeconds((frame.end_sample - frame.start_sample) / Math.max(1, sampleRateHz))}
      </span>
      {columns.map((role) => {
        const value = formatAnalyzerTableRoleValue(analyzer, frame, role);
        return (
          <span className="analyzerDataCell" key={role} title={value}>
            <HighlightedAnalyzerText query={query} text={value} />
          </span>
        );
      })}
    </div>
  );
}

export function formatAnalyzerChannelValue(analyzer: UiAnalyzerInstance, value: DecodedChannelValue) {
  return formatAnalyzerText(value.label, analyzer.displayRadix, value.value);
}

export function formatAnalyzerTableRoleValue(analyzer: UiAnalyzerInstance, frame: DecodedFrame, role: string) {
  const value = frame.channel_values.find((item) => item.role === role);
  return value ? formatAnalyzerChannelValue(analyzer, value) : "";
}

function HighlightedAnalyzerText({ query, text }: { query: string; text: string }) {
  const normalized = query.trim();
  if (!normalized) return <>{text}</>;
  const index = text.toLowerCase().indexOf(normalized.toLowerCase());
  if (index < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, index)}
      <mark>{text.slice(index, index + normalized.length)}</mark>
      {text.slice(index + normalized.length)}
    </>
  );
}

function SaleaeGoToIcon() {
  return (
    <svg aria-hidden="true" height="8" viewBox="0 0 9 8" width="9">
      <path
        clipRule="evenodd"
        d="M8.38251 3.28221L8.75336 2.90909L8.38251 2.53597L5.86198 0L5.11699 0.746248L6.77722 2.41665C5.40072 2.44137 4.30341 2.52756 3.43081 2.68882C2.38124 2.88278 1.60603 3.19407 1.06057 3.68567C0.502764 4.1884 0.24287 4.82691 0.119121 5.54781C-3.76701e-05 6.24197 -1.99676e-05 7.06173 0 7.96527V8H1C1 7.05398 1.00156 6.31786 1.10471 5.71699C1.20478 5.13398 1.39254 4.73268 1.73005 4.4285C2.0799 4.11319 2.64764 3.85048 3.61253 3.67217C4.40473 3.52577 5.4306 3.44213 6.76172 3.41712L5.11699 5.07193L5.86198 5.81818L8.38251 3.28221Z"
        fill="currentColor"
        fillRule="evenodd"
      />
    </svg>
  );
}
