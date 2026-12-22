import assert from "node:assert/strict";
import test from "node:test";
import { parseInlines, parseSafeMarkdown } from "../src/lib/safeMarkdown.ts";

test("parseSafeMarkdown parses headings, lists, code blocks, hr, and callouts", () => {
  const md = [
    "### Calibration Commit (NVM)",
    "",
    "- **Bank**: `#2`",
    "- *Status*: ~~Pending~~ Verified",
    "",
    "---",
    "",
    "```hex",
    "9F 2C 00 01",
    "```",
    "",
    "> [!WARNING] Drift exceeded `±25 ppm`",
    "> Check external XTAL load capacitance.",
  ].join("\n");

  const blocks = parseSafeMarkdown(md);
  assert.equal(blocks.length, 5);
  assert.equal(blocks[0].kind, "heading");
  if (blocks[0].kind === "heading") {
    assert.equal(blocks[0].level, 3);
  }
  assert.equal(blocks[1].kind, "list");
  if (blocks[1].kind === "list") {
    assert.equal(blocks[1].ordered, false);
    assert.equal(blocks[1].items.length, 2);
  }
  assert.equal(blocks[2].kind, "hr");
  assert.equal(blocks[3].kind, "code");
  if (blocks[3].kind === "code") {
    assert.equal(blocks[3].language, "hex");
    assert.equal(blocks[3].code, "9F 2C 00 01");
  }
  assert.equal(blocks[4].kind, "callout");
  if (blocks[4].kind === "callout") {
    assert.equal(blocks[4].tone, "warning");
    assert.equal(blocks[4].blocks.length, 1);
  }
});

test("parseSafeMarkdown parses GFM tables with column alignments and inline code pipes", () => {
  const md = [
    "| Axis | Gyro Bias | Accel Offset |",
    "| :--- | :---: | ---: |",
    "| X | `+0.14 dps` | `-2.1 mg` |",
    "| Y | `a\\|b` | `+1.4 mg` |",
  ].join("\n");

  const blocks = parseSafeMarkdown(md);
  assert.equal(blocks.length, 1);
  assert.equal(blocks[0].kind, "table");
  if (blocks[0].kind === "table") {
    assert.deepEqual(blocks[0].alignments, ["left", "center", "right"]);
    assert.equal(blocks[0].headers.length, 3);
    assert.equal(blocks[0].rows.length, 2);
    assert.deepEqual(blocks[0].rows[1][1], [{ kind: "code", text: "a|b" }]);
  }
});

test("parseSafeMarkdown never interprets raw HTML or script payloads", () => {
  const hostile = `<script>alert(1)</script> <img src=x onerror=alert(2)> **safe**`;
  const tokens = parseInlines(hostile);
  assert.deepEqual(tokens, [
    { kind: "text", text: "<script>alert(1)</script> <img src=x onerror=alert(2)> " },
    { kind: "strong", children: [{ kind: "text", text: "safe" }] },
  ]);
});

test("parseSafeMarkdown supports ERROR/CAUTION/TIP/NOTE callouts and plain blockquotes", () => {
  const blocks = parseSafeMarkdown(
    "> [!ERROR] CRC mismatch\n\n> [!TIP] Enable glitch filter\n\n> Plain quote",
  );
  assert.equal(blocks.length, 3);
  assert.equal(blocks[0].kind, "callout");
  if (blocks[0].kind === "callout") assert.equal(blocks[0].tone, "error");
  assert.equal(blocks[1].kind, "callout");
  if (blocks[1].kind === "callout") assert.equal(blocks[1].tone, "tip");
  assert.equal(blocks[2].kind, "blockquote");
});
