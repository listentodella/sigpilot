import { Fragment, useMemo, useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { DecodedFrameField, HlaFrameSeverity } from "../lib/api";
import {
  parseSafeMarkdown,
  type SafeMarkdownBlock,
  type SafeMarkdownCalloutTone,
  type SafeMarkdownInline,
} from "../lib/safeMarkdown";

function renderInlines(inlines: SafeMarkdownInline[], keyPrefix: string) {
  return inlines.map((token, index) => {
    const key = `${keyPrefix}-${index}`;
    switch (token.kind) {
      case "text":
        return <Fragment key={key}>{token.text}</Fragment>;
      case "code":
        return (
          <code className="safeMdInlineCode" key={key}>
            {token.text}
          </code>
        );
      case "strong":
        return <strong key={key}>{renderInlines(token.children, key)}</strong>;
      case "em":
        return <em key={key}>{renderInlines(token.children, key)}</em>;
      case "strike":
        return <del key={key}>{renderInlines(token.children, key)}</del>;
    }
  });
}

function calloutLabel(tone: SafeMarkdownCalloutTone): string {
  switch (tone) {
    case "error":
      return "ERROR";
    case "warning":
      return "WARNING";
    case "tip":
      return "TIP";
    default:
      return "NOTE";
  }
}

function renderBlocks(blocks: SafeMarkdownBlock[], keyPrefix: string) {
  return blocks.map((block, index) => {
    const key = `${keyPrefix}-${index}`;
    switch (block.kind) {
      case "heading": {
        const className = `safeMdHeading level${block.level}`;
        return (
          <div className={className} key={key} role="heading" aria-level={block.level + 2}>
            {renderInlines(block.inlines, key)}
          </div>
        );
      }
      case "paragraph":
        return (
          <p className="safeMdParagraph" key={key}>
            {renderInlines(block.inlines, key)}
          </p>
        );
      case "code":
        return (
          <pre className="safeMdCodeBlock" data-language={block.language || undefined} key={key}>
            <code>{block.code}</code>
          </pre>
        );
      case "table":
        return (
          <div className="safeMdTableWrap" key={key}>
            <table className="safeMdTable">
              <thead>
                <tr>
                  {block.headers.map((header, col) => (
                    <th key={`${key}-h-${col}`} style={{ textAlign: block.alignments[col] }}>
                      {renderInlines(header, `${key}-h-${col}`)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {block.rows.map((row, rowIdx) => (
                  <tr key={`${key}-r-${rowIdx}`}>
                    {row.map((cell, col) => (
                      <td
                        key={`${key}-r-${rowIdx}-c-${col}`}
                        style={{ textAlign: block.alignments[col] }}
                      >
                        {renderInlines(cell, `${key}-r-${rowIdx}-c-${col}`)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );
      case "list": {
        const Tag = block.ordered ? "ol" : "ul";
        return (
          <Tag className={`safeMdList ${block.ordered ? "ordered" : "unordered"}`} key={key}>
            {block.items.map((item, itemIdx) => (
              <li key={`${key}-li-${itemIdx}`}>{renderInlines(item, `${key}-li-${itemIdx}`)}</li>
            ))}
          </Tag>
        );
      }
      case "callout":
        return (
          <div className={`safeMdCallout tone-${block.tone}`} key={key} role="note">
            <div className="safeMdCalloutTitle">{calloutLabel(block.tone)}</div>
            <div className="safeMdCalloutBody">{renderBlocks(block.blocks, `${key}-c`)}</div>
          </div>
        );
      case "blockquote":
        return (
          <blockquote className="safeMdBlockquote" key={key}>
            {renderBlocks(block.blocks, `${key}-q`)}
          </blockquote>
        );
      case "hr":
        return <hr className="safeMdHr" key={key} />;
    }
  });
}

export function SafeMarkdownView({
  markdown,
  compact = false,
}: {
  markdown: string;
  compact?: boolean;
}) {
  const blocks = useMemo(() => parseSafeMarkdown(markdown), [markdown]);
  return (
    <div className={`safeMd${compact ? " compact" : ""}`}>{renderBlocks(blocks, "md")}</div>
  );
}

export function severityDisplayLabel(severity: HlaFrameSeverity): string {
  switch (severity) {
    case "error":
      return "ERROR";
    case "warning":
      return "WARN";
    case "success":
      return "OK";
    case "info":
      return "INFO";
  }
}

export function AnalyzerStructuredFields({
  fields,
  defaultOpen = false,
}: {
  fields: readonly DecodedFrameField[];
  defaultOpen?: boolean;
}) {
  const { t } = useTranslation("analyzers");
  const [open, setOpen] = useState(defaultOpen);
  if (fields.length === 0) return null;

  return (
    <div className="analyzerRichFields">
      <button
        aria-expanded={open}
        className="analyzerRichFieldsToggle"
        onClick={() => setOpen((current) => !current)}
        type="button"
      >
        {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        <span>{t("hlaStructuredFields", { count: fields.length })}</span>
      </button>
      {open ? (
        <dl className="analyzerRichFieldsGrid">
          {fields.map((field) => (
            <div className="analyzerRichFieldRow" key={field.name}>
              <dt className="analyzerRichFieldKey">{field.name}</dt>
              <dd className="analyzerRichFieldVal">{field.value}</dd>
            </div>
          ))}
        </dl>
      ) : null}
    </div>
  );
}
