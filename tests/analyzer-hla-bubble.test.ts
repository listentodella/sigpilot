import assert from "node:assert/strict";
import test from "node:test";
import {
  HLA_POPOVER_MARGIN_PX,
  HLA_SPILLOVER_GAP_PX,
  HLA_SPILLOVER_MAX_WIDTH_PX,
  computeBubblePopoverPosition,
  estimateHlaTextWidthPx,
  hlaBubbleSpilloverLayout,
  isHlaAnalyzerTrack,
  normalizeHlaInlineText,
  resolveBubblePopoverItems,
  shouldShowBubbleHoverCard,
} from "../src/lib/analyzerHlaBubble.ts";

test("isHlaAnalyzerTrack distinguishes HLA tracks from LLA protocol tracks", () => {
  assert.equal(isHlaAnalyzerTrack({ hla: { manifestPath: "/ext/extension.json" } }), true);
  assert.equal(isHlaAnalyzerTrack({ analyzerTypeKey: "hla" }), true);
  assert.equal(isHlaAnalyzerTrack({ roleTitle: "HLA" }), true);
  assert.equal(isHlaAnalyzerTrack({ analyzerTypeKey: "i2c", roleTitle: "SDA" }), false);
  assert.equal(isHlaAnalyzerTrack({ analyzerTypeKey: "i3c", roleTitle: "SDA" }), false);
  assert.equal(isHlaAnalyzerTrack({ analyzerTypeKey: "spi", roleTitle: "MOSI" }), false);
});

test("normalizeHlaInlineText collapses multi-line descriptions cleanly", () => {
  assert.equal(
    normalizeHlaInlineText("  Set Accel Config\n  ODR = 200 Hz\r\n\n  Range = ±8g  "),
    "Set Accel Config · ODR = 200 Hz · Range = ±8g",
  );
  assert.equal(
    normalizeHlaInlineText("Calibration Commit\n• Gyro Bias: +0.14 dps\n· Accel Offset: -2.1 mg"),
    "Calibration Commit · Gyro Bias: +0.14 dps · Accel Offset: -2.1 mg",
  );
  assert.ok(estimateHlaTextWidthPx("中文配置") > estimateHlaTextWidthPx("ABCD"));
});

test("hlaBubbleSpilloverLayout spills into idle space while keeping exact physical spanWidthPx", () => {
  // Viewport: 0..10_000 samples across 1000 px (10 samples/px).
  // Bubble spans 1000..1200 -> leftPx = 100, spanWidthPx = 20.
  // Next bubble starts at 6000 -> nextLeftPx = 600 (500 px of free idle space).
  const layout = hlaBubbleSpilloverLayout({
    startSample: 1000,
    endSample: 1200,
    nextStartSample: 6000,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["CTRL1 Write: ODR=250Hz, FSR=±8g, Low-Noise Mode"],
    multi: false,
    resultCount: 1,
  });

  assert.equal(layout.visible, true);
  assert.equal(layout.leftPx, 100);
  assert.equal(layout.spanWidthPx, 20);
  assert.equal(layout.isSpilling, true);
  assert.ok(layout.visualWidthPx > 200);
  assert.ok(layout.visualWidthPx <= HLA_SPILLOVER_MAX_WIDTH_PX);
  assert.equal(layout.inlineText, "CTRL1 Write: ODR=250Hz, FSR=±8g, Low-Noise Mode");
});

test("hlaBubbleSpilloverLayout stops strictly before the next HLA bubble without overlapping", () => {
  // Bubble spans 1000..1200 (left=100, span=20); next starts at 2400 (nextLeft=240).
  // Max allowed visualWidthPx = 240 - 100 - HLA_SPILLOVER_GAP_PX = 134.
  const layout = hlaBubbleSpilloverLayout({
    startSample: 1000,
    endSample: 1200,
    nextStartSample: 2400,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["Very long high-level analyzer description that would otherwise cross the neighbor"],
    multi: false,
    resultCount: 1,
  });

  assert.equal(layout.visible, true);
  assert.equal(layout.spanWidthPx, 20);
  assert.equal(layout.visualWidthPx, 140 - HLA_SPILLOVER_GAP_PX);
  assert.equal(layout.isSpilling, true);
  assert.equal(layout.isTruncated, true);
});

test("hlaBubbleSpilloverLayout never shrinks below spanWidthPx when neighbors touch or overlap", () => {
  const touching = hlaBubbleSpilloverLayout({
    startSample: 1000,
    endSample: 1500,
    nextStartSample: 1500,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["Long description touching next frame"],
    multi: false,
    resultCount: 1,
  });

  assert.equal(touching.spanWidthPx, 50);
  assert.equal(touching.visualWidthPx, 50);
  assert.equal(touching.isSpilling, false);
  assert.equal(touching.isTruncated, true);

  // Zoomed way in: physical span is already wider than max spillover cap.
  const zoomedIn = hlaBubbleSpilloverLayout({
    startSample: 1000,
    endSample: 6000,
    nextStartSample: 8000,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["Short label"],
    multi: false,
    resultCount: 1,
  });

  assert.equal(zoomedIn.spanWidthPx, 500);
  assert.equal(zoomedIn.visualWidthPx, 500);
  assert.equal(zoomedIn.isSpilling, false);
  assert.equal(zoomedIn.isTruncated, false);
});

test("hlaBubbleSpilloverLayout clamps at viewport right edge and hides dense slivers", () => {
  const nearRight = hlaBubbleSpilloverLayout({
    startSample: 9200,
    endSample: 9400,
    nextStartSample: null,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["Long HLA event near right edge of viewport"],
    multi: false,
    resultCount: 1,
  });
  assert.equal(nearRight.leftPx, 920);
  assert.equal(nearRight.visualWidthPx, 78); // viewportWidthPx - 2 - leftPx

  const sliver = hlaBubbleSpilloverLayout({
    startSample: 1000,
    endSample: 1050,
    nextStartSample: 1060,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["Dense event"],
    multi: false,
    resultCount: 1,
  });
  assert.equal(sliver.visualWidthPx, 5);
  assert.equal(sliver.inlineText, "");

  const multiLine = hlaBubbleSpilloverLayout({
    startSample: 1000,
    endSample: 5000,
    nextStartSample: null,
    viewportStart: 0,
    viewportSamples: 10_000,
    viewportWidthPx: 1000,
    labels: ["Line 1\nLine 2"],
    multi: false,
    resultCount: 1,
  });
  assert.equal(multiLine.inlineText, "Line 1 · Line 2");
  assert.equal(multiLine.isTruncated, true);
});

test("shouldShowBubbleHoverCard enables hover card for HLA, multi, and truncated LLA only", () => {
  assert.equal(
    shouldShowBubbleHoverCard({
      isHla: true,
      multi: false,
      labels: ["Short"],
      renderedText: "Short",
      isTruncated: false,
    }),
    true,
  );
  assert.equal(
    shouldShowBubbleHoverCard({
      isHla: false,
      multi: true,
      labels: ["0x42", "0x43"],
      renderedText: "0x42·0x43",
      isTruncated: false,
    }),
    true,
  );
  assert.equal(
    shouldShowBubbleHoverCard({
      isHla: false,
      multi: false,
      labels: ["Write to 0x6A + ACK"],
      renderedText: "0x6A",
      isTruncated: false,
    }),
    true,
  );
  assert.equal(
    shouldShowBubbleHoverCard({
      isHla: false,
      multi: false,
      labels: ["0x42"],
      renderedText: "0x42",
      isTruncated: false,
    }),
    false,
  );
});

test("resolveBubblePopoverItems resolves decoded frames first and falls back cleanly", () => {
  const decodedFrames = [
    { frame_id: 10, start_sample: 100, end_sample: 120, frame_type: "cfg", label: "Init step A", channel_values: [] },
    { frame_id: 12, start_sample: 130, end_sample: 150, frame_type: "cfg", label: "Init step B\nDetail line", channel_values: [] },
    { frame_id: 14, start_sample: 160, end_sample: 180, frame_type: "data", label: "FIFO Burst Read (64B)", channel_values: [] },
    { frame_id: 20, start_sample: 200, end_sample: 220, frame_type: "data", label: "Outside cluster", channel_values: [] },
  ];

  const items = resolveBubblePopoverItems({
    analyzer: { decodedFrames },
    frameBegin: 11,
    frameEnd: 16,
    fallbackLabels: ["Short A", "Short B"],
    resultCount: 3,
    maxItems: 10,
  });

  assert.equal(items.length, 2);
  assert.equal(items[0].frameId, 12);
  assert.equal(items[0].frameType, "cfg");
  assert.equal(items[0].label, "Init step B\nDetail line");
  assert.equal(items[1].frameId, 14);
  assert.equal(items[1].label, "FIFO Burst Read (64B)");

  const fallback = resolveBubblePopoverItems({
    analyzer: { decodedFrames: [] },
    frameBegin: 0,
    frameEnd: 2,
    fallbackLabels: ["Fallback 1", "Fallback 2"],
    resultCount: 2,
    maxItems: 1,
  });
  assert.equal(fallback.length, 1);
  assert.equal(fallback[0].label, "Fallback 1");
  assert.equal(fallback[0].frameId, 0);
});

test("computeBubblePopoverPosition flips above near bottom and clamps horizontally", () => {
  const below = computeBubblePopoverPosition({
    anchorLeftPx: 120,
    anchorWidthPx: 80,
    anchorTopPx: 40,
    anchorHeightPx: 16,
    overlayWidthPx: 1000,
    overlayHeightPx: 500,
    pinned: true,
  });
  assert.equal(below.placement, "below");
  assert.equal(below.topPx, 64);
  assert.equal(below.bottomPx, null);
  assert.equal(below.leftPx, 120);

  const above = computeBubblePopoverPosition({
    anchorLeftPx: 920,
    anchorWidthPx: 40,
    anchorTopPx: 440,
    anchorHeightPx: 16,
    overlayWidthPx: 1000,
    overlayHeightPx: 500,
    pinned: true,
  });
  assert.equal(above.placement, "above");
  assert.equal(above.topPx, null);
  assert.equal(above.bottomPx, 500 - 440 + 8);
  assert.equal(above.leftPx, 1000 - above.widthPx - HLA_POPOVER_MARGIN_PX);
  assert.ok(above.caretLeftPx >= 16 && above.caretLeftPx <= above.widthPx - 16);
});
