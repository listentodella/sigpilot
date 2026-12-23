import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  buildHlaAiPrompt,
  HLA_GUIDE_DOC_PATH,
  HLA_SHOWCASE_DIR_PATH,
  HLA_SHOWCASE_MANIFEST_JSON,
  HLA_SHOWCASE_PREVIEW_CARDS,
} from "../src/lib/hlaShowcase.ts";
import { parseSafeMarkdown } from "../src/lib/safeMarkdown.ts";

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

test("examples/hla/rich-markdown-showcase manifest matches UI showcase constant", () => {
  const manifestPath = path.join(REPO_ROOT, HLA_SHOWCASE_DIR_PATH, "extension.json");
  const raw = fs.readFileSync(manifestPath, "utf8").trim();
  assert.equal(raw, HLA_SHOWCASE_MANIFEST_JSON.trim());

  const parsed = JSON.parse(raw) as {
    extensions: Record<string, { type: string; entryPoint: string }>;
  };
  const features = Object.values(parsed.extensions);
  assert.equal(features.length, 1);
  assert.equal(features[0].type, "HighLevelAnalyzer");
  assert.equal(features[0].entryPoint, "HighLevelAnalyzer.RichMarkdownShowcaseHla");
});

test("showcase Python implementation and authoring guide exist and cover full rich contract", () => {
  const pyPath = path.join(REPO_ROOT, HLA_SHOWCASE_DIR_PATH, "HighLevelAnalyzer.py");
  const pySource = fs.readFileSync(pyPath, "utf8");
  for (const token of [
    "from sigpilot.analyzers import",
    "StringSetting",
    "NumberSetting",
    "ChoicesSetting",
    "Severity",
    "callout",
    "markdown_table",
    "code_block",
    "hex_dump",
    "detail_markdown",
    "_markdown",
    "_severity",
    "[!NOTE]",
    "[!TIP]",
  ]) {
    assert.ok(pySource.includes(token), `expected ${token} in showcase HighLevelAnalyzer.py`);
  }

  const guidePath = path.join(REPO_ROOT, HLA_GUIDE_DOC_PATH);
  const guide = fs.readFileSync(guidePath, "utf8");
  assert.ok(guide.includes("sigpilot.analyzers"));
  assert.ok(guide.includes(HLA_SHOWCASE_DIR_PATH));
  assert.ok(guide.includes("detail_markdown"));
  assert.ok(guide.includes("_severity"));
});

test("HLA_SHOWCASE_PREVIEW_CARDS covers all 4 severities and parses cleanly as Safe Markdown", () => {
  const severities = new Set(HLA_SHOWCASE_PREVIEW_CARDS.map((card) => card.severity));
  assert.deepEqual(severities, new Set(["success", "info", "warning", "error"]));

  const blockKinds = new Set<string>();
  const calloutTones = new Set<string>();
  for (const card of HLA_SHOWCASE_PREVIEW_CARDS) {
    const blocks = parseSafeMarkdown(card.markdown);
    assert.ok(blocks.length > 0, `expected parsed blocks for ${card.id}`);
    for (const block of blocks) {
      blockKinds.add(block.kind);
      if (block.kind === "callout") calloutTones.add(block.tone);
    }
  }
  for (const kind of ["heading", "table", "code", "list", "hr", "callout"]) {
    assert.ok(blockKinds.has(kind), `expected showcase cards to demonstrate block kind "${kind}"`);
  }
  assert.deepEqual(calloutTones, new Set(["tip", "note", "warning", "error"]));
});

test("buildHlaAiPrompt emits complete bilingual prompts referencing showcase and contract", () => {
  for (const locale of ["zh-CN", "en"]) {
    const prompt = buildHlaAiPrompt(locale);
    assert.ok(prompt.includes(HLA_SHOWCASE_DIR_PATH));
    assert.ok(prompt.includes(HLA_GUIDE_DOC_PATH));
    assert.ok(prompt.includes("detail_markdown"));
    assert.ok(prompt.includes("_markdown"));
    assert.ok(prompt.includes("_severity"));
    assert.ok(prompt.includes("sigpilot hla install"));
  }
});
