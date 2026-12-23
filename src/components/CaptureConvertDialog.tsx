import { ArrowRightLeft, CheckCircle2, FolderOpen, X } from "lucide-react";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertCaptureFile, type CaptureConvertResult } from "../lib/api";
import {
  captureExtensionFromPath,
  companionPathFor,
  CONVERT_TARGET_FORMATS,
  OPEN_CAPTURE_EXTENSIONS,
  type ConvertTargetFormat,
} from "../lib/captureFormats";
import { formatBytes, formatRate, formatSamples } from "../lib/format";

interface CaptureConvertDialogProps {
  initialInputPath?: string | null;
  onClose: () => void;
  onOpenConverted?: (path: string) => void;
}

const TARGET_FORMAT_OPTIONS: Array<{
  id: ConvertTargetFormat;
  labelKey: string;
  descKey: string;
  filterName: string;
}> = [
  {
    id: "sigcap",
    labelKey: "formatSigcapLabel",
    descKey: "formatSigcapDesc",
    filterName: "SigPilot Capture",
  },
  {
    id: "sal",
    labelKey: "formatSalLabel",
    descKey: "formatSalDesc",
    filterName: "Saleae Logic 2",
  },
  {
    id: "sr",
    labelKey: "formatSrLabel",
    descKey: "formatSrDesc",
    filterName: "PulseView / sigrok",
  },
  {
    id: "vcd",
    labelKey: "formatVcdLabel",
    descKey: "formatVcdDesc",
    filterName: "GTKWave / VCD",
  },
];

function defaultTargetForInput(inputPath: string): ConvertTargetFormat {
  const ext = captureExtensionFromPath(inputPath);
  return ext === "sigcap" ? "sal" : "sigcap";
}

export function CaptureConvertDialog({
  initialInputPath,
  onClose,
  onOpenConverted,
}: CaptureConvertDialogProps) {
  const { t } = useTranslation();
  const dialogRef = useRef<HTMLElement>(null);
  const initialSource = initialInputPath?.trim() ?? "";
  const initialTarget = defaultTargetForInput(initialSource);
  const [inputPath, setInputPath] = useState(initialSource);
  const [targetFormat, setTargetFormat] = useState<ConvertTargetFormat>(initialTarget);
  const [outputPath, setOutputPath] = useState(
    initialSource ? companionPathFor(initialSource, initialTarget) : "",
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<CaptureConvertResult | null>(null);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }
    }
    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  function applySourcePath(nextPath: string) {
    setInputPath(nextPath);
    const nextTarget = defaultTargetForInput(nextPath);
    setTargetFormat(nextTarget);
    setOutputPath(nextPath ? companionPathFor(nextPath, nextTarget) : "");
    setError(null);
    setResult(null);
  }

  function handleSelectTargetFormat(nextFormat: ConvertTargetFormat) {
    setTargetFormat(nextFormat);
    if (outputPath.trim()) {
      setOutputPath(companionPathFor(outputPath, nextFormat));
    } else if (inputPath.trim()) {
      setOutputPath(companionPathFor(inputPath, nextFormat));
    }
    setError(null);
    setResult(null);
  }

  async function handleBrowseInput() {
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [
          {
            name: "Logic Capture",
            extensions: [...OPEN_CAPTURE_EXTENSIONS],
          },
        ],
      });
      if (typeof selected === "string") {
        applySourcePath(selected);
      }
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleBrowseOutput() {
    try {
      const option = TARGET_FORMAT_OPTIONS.find((item) => item.id === targetFormat);
      const selected = await saveDialog({
        defaultPath:
          outputPath.trim() ||
          (inputPath.trim()
            ? companionPathFor(inputPath, targetFormat)
            : `capture.${targetFormat}`),
        filters: [
          {
            name: option?.filterName ?? targetFormat.toUpperCase(),
            extensions: [targetFormat],
          },
        ],
      });
      if (selected) {
        setOutputPath(selected);
        const pickedExt = captureExtensionFromPath(selected);
        if (pickedExt && (CONVERT_TARGET_FORMATS as readonly string[]).includes(pickedExt)) {
          setTargetFormat(pickedExt as ConvertTargetFormat);
        }
        setError(null);
        setResult(null);
      }
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleConvert(event: React.FormEvent) {
    event.preventDefault();
    const src = inputPath.trim();
    const dst = outputPath.trim();
    if (!src || !dst) return;
    if (src === dst) {
      setError(t("convertSamePathError"));
      return;
    }
    setBusy(true);
    setError(null);
    setResult(null);
    try {
      const converted = await convertCaptureFile(src, dst);
      setResult(converted);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const canSubmit = Boolean(inputPath.trim() && outputPath.trim()) && !busy;

  return (
    <div
      className="preferencesBackdrop"
      data-testid="capture-convert-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <section
        ref={dialogRef}
        aria-labelledby="capture-convert-title"
        aria-modal="true"
        className="preferencesDialog captureConvertDialog"
        data-testid="capture-convert-dialog"
        role="dialog"
      >
        <header className="preferencesHeader">
          <div className="captureConvertHeaderTitle">
            <ArrowRightLeft aria-hidden size={16} />
            <h2 id="capture-convert-title">{t("convertDialogTitle")}</h2>
          </div>
          <button aria-label={t("cancel")} onClick={onClose} type="button">
            <X aria-hidden size={16} />
          </button>
        </header>

        <form className="preferencesContent captureConvertBody" onSubmit={handleConvert}>
          <p className="captureConvertIntro">{t("convertDialogSubtitle")}</p>

          <div className="captureConvertField">
            <label htmlFor="convert-input-path">{t("convertInputLabel")}</label>
            <div className="captureConvertPathRow">
              <input
                id="convert-input-path"
                data-testid="convert-input-path"
                placeholder={t("convertInputPlaceholder")}
                value={inputPath}
                onChange={(event) => {
                  setInputPath(event.target.value);
                  setError(null);
                  setResult(null);
                }}
              />
              <button
                className="trimDialogButton transparent"
                type="button"
                onClick={() => void handleBrowseInput()}
              >
                <FolderOpen size={14} />
                {t("convertBrowse")}
              </button>
            </div>
          </div>

          <div className="captureConvertField">
            <span className="captureConvertFieldLabel">{t("convertTargetFormatLabel")}</span>
            <div className="captureConvertFormatGrid" role="radiogroup" aria-label={t("convertTargetFormatLabel")}>
              {TARGET_FORMAT_OPTIONS.map((option) => {
                const active = targetFormat === option.id;
                return (
                  <button
                    key={option.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    data-testid={`convert-format-${option.id}`}
                    className={`captureConvertFormatCard ${active ? "active" : ""}`}
                    onClick={() => handleSelectTargetFormat(option.id)}
                  >
                    <span className="captureConvertFormatName">
                      {t(option.labelKey)}
                      <code>.{option.id}</code>
                    </span>
                    <span className="captureConvertFormatDesc">{t(option.descKey)}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="captureConvertField">
            <label htmlFor="convert-output-path">{t("convertOutputLabel")}</label>
            <div className="captureConvertPathRow">
              <input
                id="convert-output-path"
                data-testid="convert-output-path"
                placeholder={t("convertOutputPlaceholder", { ext: targetFormat })}
                value={outputPath}
                onChange={(event) => {
                  setOutputPath(event.target.value);
                  setError(null);
                  setResult(null);
                }}
              />
              <button
                className="trimDialogButton transparent"
                type="button"
                onClick={() => void handleBrowseOutput()}
              >
                <FolderOpen size={14} />
                {t("convertBrowse")}
              </button>
            </div>
          </div>

          {error && (
            <div className="captureConvertFeedback error" role="alert">
              {error}
            </div>
          )}

          {result && (
            <div className="captureConvertFeedback success" role="status" data-testid="convert-success-card">
              <div className="captureConvertFeedbackHead">
                <CheckCircle2 size={15} />
                <strong>{t("convertSuccessTitle")}</strong>
              </div>
              <div className="captureConvertFeedbackPath">{result.output_path}</div>
              <div className="captureConvertFeedbackMeta">
                <span>{t("convertMetaChannels", { count: result.channel_count })}</span>
                <span>{formatRate(result.sample_rate_hz)}</span>
                <span>{formatSamples(result.sample_count)}</span>
                <span>{t("convertMetaTransitions", { count: result.total_transitions })}</span>
                <span>{formatBytes(result.output_bytes)}</span>
              </div>
            </div>
          )}

          <footer className="trimDialogActions captureConvertActions">
            <button className="trimDialogButton transparent" type="button" onClick={onClose}>
              {t("cancel")}
            </button>
            {result && onOpenConverted && (
              <button
                className="trimDialogButton transparent"
                type="button"
                onClick={() => {
                  const target = result.output_path;
                  onClose();
                  onOpenConverted(target);
                }}
              >
                {t("convertOpenOutput")}
              </button>
            )}
            <button
              className="trimDialogButton captureConvertPrimaryButton"
              type="submit"
              disabled={!canSubmit}
              data-testid="convert-submit"
            >
              {busy ? t("converting") : t("convertRunAction")}
            </button>
          </footer>
        </form>
      </section>
    </div>
  );
}
