import { BookOpen, Check, Code2, Copy, Sparkles, Terminal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import {
  buildHlaAiPrompt,
  HLA_GUIDE_DOC_PATH,
  HLA_SHOWCASE_CLI_INSTALL_CMD,
  HLA_SHOWCASE_DIR_PATH,
  HLA_SHOWCASE_MANIFEST_JSON,
  HLA_SHOWCASE_PREVIEW_CARDS,
  HLA_SHOWCASE_PYTHON_SNIPPET,
} from "../lib/hlaShowcase";
import {
  AnalyzerStructuredFields,
  SafeMarkdownView,
  severityDisplayLabel,
} from "./SafeMarkdownView";

export type HlaReferenceTab = "preview" | "sample" | "ai";

export function HlaReferenceModal({
  initialTab = "preview",
  onClose,
}: {
  initialTab?: HlaReferenceTab;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation("extensions");
  const [tab, setTab] = useState<HlaReferenceTab>(initialTab);
  const [selectedCardId, setSelectedCardId] = useState<string>(HLA_SHOWCASE_PREVIEW_CARDS[0].id);
  const [sampleFile, setSampleFile] = useState<"python" | "manifest">("python");
  const [copiedKey, setCopiedKey] = useState("");
  const timerRef = useRef<number | null>(null);

  const activeCard = useMemo(
    () =>
      HLA_SHOWCASE_PREVIEW_CARDS.find((card) => card.id === selectedCardId) ??
      HLA_SHOWCASE_PREVIEW_CARDS[0],
    [selectedCardId],
  );
  const aiPrompt = useMemo(() => buildHlaAiPrompt(i18n.language || "en"), [i18n.language]);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    }
    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  useEffect(
    () => () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    },
    [],
  );

  function copyText(text: string, key: string) {
    void navigator.clipboard
      ?.writeText(text)
      .then(() => {
        setCopiedKey(key);
        if (timerRef.current !== null) window.clearTimeout(timerRef.current);
        timerRef.current = window.setTimeout(() => {
          timerRef.current = null;
          setCopiedKey((current) => (current === key ? "" : current));
        }, 1600);
      })
      .catch(() => {
        setCopiedKey("");
      });
  }

  return createPortal(
    <div className="hlaRefBackdrop" onMouseDown={onClose} role="presentation">
      <section
        aria-labelledby="hla-ref-title"
        aria-modal="true"
        className="hlaRefModal"
        onMouseDown={(event) => event.stopPropagation()}
        role="dialog"
      >
        <header className="hlaRefHeader">
          <div className="hlaRefTitleGroup">
            <BookOpen size={16} />
            <div>
              <h2 id="hla-ref-title">{t("hlaRefTitle")}</h2>
              <p>{t("hlaRefSubtitle")}</p>
            </div>
          </div>
          <button aria-label={t("close")} className="hlaRefClose" onClick={onClose} type="button">
            <X size={15} />
          </button>
        </header>

        <div className="hlaRefPathBar">
          <span>
            {t("hlaRefSamplePathLabel")} <code>{HLA_SHOWCASE_DIR_PATH}</code>
          </span>
          <span>
            {t("hlaRefDocPathLabel")} <code>{HLA_GUIDE_DOC_PATH}</code>
          </span>
          <button
            className="hlaRefQuickCopy"
            onClick={() => copyText(aiPrompt, "header-ai")}
            type="button"
          >
            {copiedKey === "header-ai" ? <Check size={12} /> : <Sparkles size={12} />}
            <span>{copiedKey === "header-ai" ? t("hlaRefCopied") : t("hlaRefCopyAiPrompt")}</span>
          </button>
        </div>

        <nav aria-label={t("hlaRefTitle")} className="hlaRefTabs" role="tablist">
          <button
            aria-selected={tab === "preview"}
            className={tab === "preview" ? "active" : ""}
            onClick={() => setTab("preview")}
            role="tab"
            type="button"
          >
            <BookOpen size={13} />
            <span>{t("hlaRefTabPreview")}</span>
          </button>
          <button
            aria-selected={tab === "sample"}
            className={tab === "sample" ? "active" : ""}
            onClick={() => setTab("sample")}
            role="tab"
            type="button"
          >
            <Code2 size={13} />
            <span>{t("hlaRefTabSample")}</span>
          </button>
          <button
            aria-selected={tab === "ai"}
            className={tab === "ai" ? "active" : ""}
            onClick={() => setTab("ai")}
            role="tab"
            type="button"
          >
            <Sparkles size={13} />
            <span>{t("hlaRefTabAiPrompt")}</span>
          </button>
        </nav>

        <div className="hlaRefBody">
          {tab === "preview" && (
            <div className="hlaRefPreviewPane">
              <div className="hlaRefSeveritySwitcher">
                {HLA_SHOWCASE_PREVIEW_CARDS.map((card) => (
                  <button
                    className={`hlaRefSeverityButton ${card.id === activeCard.id ? "active" : ""}`}
                    data-severity={card.severity}
                    key={card.id}
                    onClick={() => setSelectedCardId(card.id)}
                    type="button"
                  >
                    <span className={`analyzerSeverityChip severity-${card.severity}`}>
                      {severityDisplayLabel(card.severity)}
                    </span>
                    <code>{card.frameType}</code>
                  </button>
                ))}
              </div>

              <div className="hlaRefPillDemoRow">
                <span className="hlaRefPillDemoLabel">{t("hlaRefWaveformPillLabel")}</span>
                <div className="hlaRefPillDemo" data-severity={activeCard.severity}>
                  <span>{activeCard.pillText}</span>
                </div>
                <span className="hlaRefSourceBadge">
                  {activeCard.sourceKind === "template"
                    ? t("hlaRefSourceTemplate")
                    : t("hlaRefSourceDynamic")}
                </span>
              </div>

              <div className="hlaRefPreviewCard" data-severity={activeCard.severity}>
                <div className="hlaRefPreviewCardHeader">
                  <span className="hlaRefPreviewDot" />
                  <strong>Rich Markdown Showcase</strong>
                  <span className={`analyzerSeverityChip severity-${activeCard.severity}`}>
                    {severityDisplayLabel(activeCard.severity)}
                  </span>
                  <code className="hlaRefPreviewType">{activeCard.frameType}</code>
                </div>
                <div className="hlaRefPreviewCardBody">
                  <SafeMarkdownView markdown={activeCard.markdown} />
                </div>
                <AnalyzerStructuredFields fields={activeCard.fields} />
              </div>

              <p className="hlaRefCompatNote">{t("hlaRefCompatNote")}</p>
            </div>
          )}

          {tab === "sample" && (
            <div className="hlaRefCodePane">
              <div className="hlaRefCodeToolbar">
                <div className="hlaRefFileTabs">
                  <button
                    className={sampleFile === "python" ? "active" : ""}
                    onClick={() => setSampleFile("python")}
                    type="button"
                  >
                    HighLevelAnalyzer.py
                  </button>
                  <button
                    className={sampleFile === "manifest" ? "active" : ""}
                    onClick={() => setSampleFile("manifest")}
                    type="button"
                  >
                    extension.json
                  </button>
                </div>
                <button
                  className="hlaRefCopyButton"
                  onClick={() =>
                    copyText(
                      sampleFile === "python"
                        ? HLA_SHOWCASE_PYTHON_SNIPPET
                        : HLA_SHOWCASE_MANIFEST_JSON,
                      `code-${sampleFile}`,
                    )
                  }
                  type="button"
                >
                  {copiedKey === `code-${sampleFile}` ? <Check size={12} /> : <Copy size={12} />}
                  <span>
                    {copiedKey === `code-${sampleFile}` ? t("hlaRefCopied") : t("hlaRefCopyCode")}
                  </span>
                </button>
              </div>
              <pre className="hlaRefCodeBlock">
                <code>
                  {sampleFile === "python"
                    ? HLA_SHOWCASE_PYTHON_SNIPPET
                    : HLA_SHOWCASE_MANIFEST_JSON}
                </code>
              </pre>
              <div className="hlaRefCliBox">
                <div className="hlaRefCliHeader">
                  <Terminal size={12} />
                  <span>{t("hlaRefCliLabel")}</span>
                  <button
                    className="hlaRefCopyButton"
                    onClick={() => copyText(HLA_SHOWCASE_CLI_INSTALL_CMD, "cli")}
                    type="button"
                  >
                    {copiedKey === "cli" ? <Check size={12} /> : <Copy size={12} />}
                    <span>{copiedKey === "cli" ? t("hlaRefCopied") : t("hlaRefCopyCode")}</span>
                  </button>
                </div>
                <code>{HLA_SHOWCASE_CLI_INSTALL_CMD}</code>
              </div>
            </div>
          )}

          {tab === "ai" && (
            <div className="hlaRefAiPane">
              <p className="hlaRefAiIntro">{t("hlaRefAiIntro")}</p>
              <textarea
                aria-label={t("hlaRefTabAiPrompt")}
                className="hlaRefAiTextarea"
                onFocus={(event) => event.target.select()}
                readOnly
                rows={13}
                spellCheck={false}
                value={aiPrompt}
              />
              <div className="hlaRefAiFooter">
                <button
                  className="hlaRefPrimaryButton"
                  onClick={() => copyText(aiPrompt, "ai-main")}
                  type="button"
                >
                  {copiedKey === "ai-main" ? <Check size={13} /> : <Copy size={13} />}
                  <span>
                    {copiedKey === "ai-main" ? t("hlaRefCopied") : t("hlaRefCopyAiPrompt")}
                  </span>
                </button>
                <span className="hlaRefAiTip">{t("hlaRefAiTip")}</span>
              </div>
            </div>
          )}
        </div>
      </section>
    </div>,
    document.body,
  );
}
