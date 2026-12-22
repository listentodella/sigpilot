/**
 * Dependency-free, XSS-safe Markdown subset parser for High-Level Analyzer
 * (HLA) frame details. Raw HTML is never interpreted — it stays literal text.
 */

export type SafeMarkdownAlign = "left" | "center" | "right";
export type SafeMarkdownCalloutTone = "note" | "tip" | "warning" | "error";

export type SafeMarkdownInline =
  | { kind: "text"; text: string }
  | { kind: "code"; text: string }
  | { kind: "strong"; children: SafeMarkdownInline[] }
  | { kind: "em"; children: SafeMarkdownInline[] }
  | { kind: "strike"; children: SafeMarkdownInline[] };

export type SafeMarkdownBlock =
  | { kind: "heading"; level: 1 | 2 | 3 | 4; inlines: SafeMarkdownInline[] }
  | { kind: "paragraph"; inlines: SafeMarkdownInline[] }
  | { kind: "code"; language: string; code: string }
  | {
      kind: "table";
      headers: SafeMarkdownInline[][];
      alignments: SafeMarkdownAlign[];
      rows: SafeMarkdownInline[][][];
    }
  | { kind: "list"; ordered: boolean; items: SafeMarkdownInline[][] }
  | {
      kind: "callout";
      tone: SafeMarkdownCalloutTone;
      title?: string;
      blocks: SafeMarkdownBlock[];
    }
  | { kind: "blockquote"; blocks: SafeMarkdownBlock[] }
  | { kind: "hr" };

const MAX_MARKDOWN_LENGTH = 32_768;
const MAX_BLOCKQUOTE_DEPTH = 3;

const HEADING_RE = /^(#{1,4})\s+(.*)$/;
const HR_RE = /^\s*(?:-{3,}|\*{3,}|_{3,})\s*$/;
const FENCE_RE = /^```([A-Za-z0-9_+-]*)\s*$/;
const UNORDERED_ITEM_RE = /^\s*(?:[-*•])\s+(.*)$/;
const ORDERED_ITEM_RE = /^\s*\d+\.\s+(.*)$/;
const CALLOUT_RE = /^\[!(NOTE|TIP|WARNING|ERROR|CAUTION)\](?:\s+(.*))?$/i;

export function parseSafeMarkdown(source: string): SafeMarkdownBlock[] {
  const clamped =
    source.length > MAX_MARKDOWN_LENGTH
      ? `${source.slice(0, MAX_MARKDOWN_LENGTH)}\n…`
      : source;
  const lines = clamped.replace(/\r\n?/g, "\n").split("\n");
  return parseBlocks(lines, 0);
}

function parseBlocks(lines: string[], depth: number): SafeMarkdownBlock[] {
  const blocks: SafeMarkdownBlock[] = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }

    // Fenced code block
    const fenceMatch = line.trimStart().match(FENCE_RE);
    if (fenceMatch) {
      const language = fenceMatch[1] ?? "";
      const codeLines: string[] = [];
      index += 1;
      while (index < lines.length && !lines[index].trimStart().startsWith("```")) {
        codeLines.push(lines[index]);
        index += 1;
      }
      if (index < lines.length) index += 1; // closing fence
      blocks.push({ kind: "code", language, code: codeLines.join("\n") });
      continue;
    }

    // Horizontal rule
    if (HR_RE.test(line)) {
      blocks.push({ kind: "hr" });
      index += 1;
      continue;
    }

    // ATX Heading (# .. ####)
    const headingMatch = line.trimStart().match(HEADING_RE);
    if (headingMatch) {
      const level = Math.min(4, Math.max(1, headingMatch[1].length)) as 1 | 2 | 3 | 4;
      blocks.push({
        kind: "heading",
        level,
        inlines: parseInlines(headingMatch[2].trim()),
      });
      index += 1;
      continue;
    }

    // Blockquote / GitHub-style Callout (> [!WARNING] ...)
    if (line.trimStart().startsWith(">")) {
      const quoteLines: string[] = [];
      while (index < lines.length && lines[index].trimStart().startsWith(">")) {
        quoteLines.push(lines[index].trimStart().replace(/^>\s?/, ""));
        index += 1;
      }
      const firstLine = quoteLines[0]?.trim() ?? "";
      const calloutMatch = firstLine.match(CALLOUT_RE);
      if (calloutMatch) {
        const rawTag = calloutMatch[1].toUpperCase();
        const tone: SafeMarkdownCalloutTone =
          rawTag === "CAUTION" || rawTag === "ERROR"
            ? "error"
            : rawTag === "WARNING"
              ? "warning"
              : rawTag === "TIP"
                ? "tip"
                : "note";
        const inlineRest = calloutMatch[2]?.trim() ?? "";
        const bodyLines = inlineRest
          ? [inlineRest, ...quoteLines.slice(1)]
          : quoteLines.slice(1);
        const innerBlocks =
          depth < MAX_BLOCKQUOTE_DEPTH
            ? parseBlocks(bodyLines, depth + 1)
            : [{ kind: "paragraph" as const, inlines: parseInlines(bodyLines.join("\n")) }];
        blocks.push({
          kind: "callout",
          tone,
          blocks: innerBlocks,
        });
      } else {
        const innerBlocks =
          depth < MAX_BLOCKQUOTE_DEPTH
            ? parseBlocks(quoteLines, depth + 1)
            : [{ kind: "paragraph" as const, inlines: parseInlines(quoteLines.join("\n")) }];
        blocks.push({ kind: "blockquote", blocks: innerBlocks });
      }
      continue;
    }

    // GFM Table (header row + separator row)
    if (
      index + 1 < lines.length &&
      line.includes("|") &&
      isTableSeparatorLine(lines[index + 1])
    ) {
      const headerCells = splitTableCells(line);
      const alignments = parseTableAlignments(lines[index + 1], headerCells.length);
      index += 2;
      const rows: SafeMarkdownInline[][][] = [];
      while (index < lines.length && lines[index].trim() && lines[index].includes("|")) {
        const rawCells = splitTableCells(lines[index]);
        const normalized: SafeMarkdownInline[][] = [];
        for (let col = 0; col < headerCells.length; col += 1) {
          normalized.push(parseInlines(rawCells[col] ?? ""));
        }
        rows.push(normalized);
        index += 1;
      }
      blocks.push({
        kind: "table",
        headers: headerCells.map((cell) => parseInlines(cell)),
        alignments,
        rows,
      });
      continue;
    }

    // Unordered or ordered list
    const unorderedMatch = line.match(UNORDERED_ITEM_RE);
    const orderedMatch = !unorderedMatch ? line.match(ORDERED_ITEM_RE) : null;
    if (unorderedMatch || orderedMatch) {
      const ordered = Boolean(orderedMatch);
      const pattern = ordered ? ORDERED_ITEM_RE : UNORDERED_ITEM_RE;
      const items: SafeMarkdownInline[][] = [];
      while (index < lines.length) {
        const itemMatch = lines[index].match(pattern);
        if (!itemMatch) break;
        items.push(parseInlines(itemMatch[1].trim()));
        index += 1;
      }
      blocks.push({ kind: "list", ordered, items });
      continue;
    }

    // Paragraph (join contiguous non-block lines)
    const paraLines: string[] = [line];
    index += 1;
    while (index < lines.length) {
      const candidate = lines[index];
      if (
        !candidate.trim() ||
        candidate.trimStart().startsWith("```") ||
        candidate.trimStart().startsWith(">") ||
        HEADING_RE.test(candidate.trimStart()) ||
        HR_RE.test(candidate) ||
        UNORDERED_ITEM_RE.test(candidate) ||
        ORDERED_ITEM_RE.test(candidate) ||
        (index + 1 < lines.length &&
          candidate.includes("|") &&
          isTableSeparatorLine(lines[index + 1]))
      ) {
        break;
      }
      paraLines.push(candidate);
      index += 1;
    }
    blocks.push({
      kind: "paragraph",
      inlines: parseInlines(paraLines.join("\n")),
    });
  }

  return blocks;
}

function splitTableCells(line: string): string[] {
  let trimmed = line.trim();
  if (trimmed.startsWith("|")) trimmed = trimmed.slice(1);
  if (trimmed.endsWith("|")) trimmed = trimmed.slice(0, -1);
  const cells: string[] = [];
  let current = "";
  let inCode = false;
  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i];
    if (ch === "\\" && i + 1 < trimmed.length && trimmed[i + 1] === "|") {
      current += "|";
      i += 1;
      continue;
    }
    if (ch === "`") {
      inCode = !inCode;
      current += ch;
      continue;
    }
    if (ch === "|" && !inCode) {
      cells.push(current.trim());
      current = "";
    } else {
      current += ch;
    }
  }
  cells.push(current.trim());
  return cells;
}

function isTableSeparatorLine(line: string): boolean {
  if (!line.includes("-")) return false;
  const cells = splitTableCells(line);
  return cells.length > 0 && cells.every((cell) => /^:?-{3,}:?$/.test(cell));
}

function parseTableAlignments(line: string, columnCount: number): SafeMarkdownAlign[] {
  const cells = splitTableCells(line);
  const alignments: SafeMarkdownAlign[] = [];
  for (let col = 0; col < columnCount; col += 1) {
    const spec = cells[col] ?? "---";
    const left = spec.startsWith(":");
    const right = spec.endsWith(":");
    if (left && right) alignments.push("center");
    else if (right) alignments.push("right");
    else alignments.push("left");
  }
  return alignments;
}

export function parseInlines(text: string): SafeMarkdownInline[] {
  const tokens: SafeMarkdownInline[] = [];
  let buffer = "";
  let i = 0;

  const flushText = () => {
    if (buffer) {
      tokens.push({ kind: "text", text: buffer });
      buffer = "";
    }
  };

  while (i < text.length) {
    const ch = text[i];

    // Escaped markdown punctuation
    if (ch === "\\" && i + 1 < text.length && /[\\`*_{}[\]()#+\-.!~|]/.test(text[i + 1])) {
      buffer += text[i + 1];
      i += 2;
      continue;
    }

    // Inline code `...`
    if (ch === "`") {
      const end = text.indexOf("`", i + 1);
      if (end > i + 1) {
        flushText();
        tokens.push({ kind: "code", text: text.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }

    // Bold **...**
    if (ch === "*" && text[i + 1] === "*") {
      const end = text.indexOf("**", i + 2);
      if (end > i + 2) {
        flushText();
        tokens.push({ kind: "strong", children: parseInlines(text.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    // Strikethrough ~~...~~
    if (ch === "~" && text[i + 1] === "~") {
      const end = text.indexOf("~~", i + 2);
      if (end > i + 2) {
        flushText();
        tokens.push({ kind: "strike", children: parseInlines(text.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    // Italic *...* (avoid matching standalone bullet or math like 2 * 3)
    if (ch === "*" && text[i + 1] && text[i + 1] !== " " && text[i + 1] !== "*") {
      const end = text.indexOf("*", i + 1);
      if (end > i + 1 && text[end - 1] !== " ") {
        flushText();
        tokens.push({ kind: "em", children: parseInlines(text.slice(i + 1, end)) });
        i = end + 1;
        continue;
      }
    }

    buffer += ch;
    i += 1;
  }

  flushText();
  return tokens;
}
