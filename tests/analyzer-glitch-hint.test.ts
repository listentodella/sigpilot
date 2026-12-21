import assert from "node:assert/strict";
import test from "node:test";
import {
  detectI3cGlitchHintBanner,
  i3cBubbleHasGlitchErrorText,
  i3cGlitchMitigationHintForFrame,
  nextGlitchFilterStepNs,
} from "../src/lib/analyzerGlitchHint.ts";
import { createAnalyzerInstance } from "../src/lib/analyzers.ts";
import type { DecodedFrame } from "../src/lib/api.ts";

function makeI3cAnalyzer(sclGlitchNs = 0, sdaGlitchNs = 0) {
  return {
    ...createAnalyzerInstance("I3C", [], 0, "saleae_native"),
    nativeDecoderId: "i3c",
    nativeProtocolName: "I3C",
    nativeOptions: {
      scl_glitch_filter_ns: sclGlitchNs,
      sda_glitch_filter_ns: sdaGlitchNs,
    },
  };
}

const incompleteByteErrorFrame: DecodedFrame = {
  frame_id: 7,
  start_sample: 8521648,
  end_sample: 8523110,
  frame_type: "error",
  label: "Error: repeated START before a complete SDR byte",
  value: null,
  channel_values: [],
  protocol_markers: [{ channel: 1, sample: 8521648, kind: "error_x" }],
};

const parityErrorFrame: DecodedFrame = {
  frame_id: 12,
  start_sample: 902576,
  end_sample: 903023,
  frame_type: "ccc",
  label: "CCC 0x84 parity_ok=false",
  value: 0x84,
  channel_values: [],
  protocol_markers: [{ channel: 1, sample: 903000, kind: "i3c_parity_error" }],
};

const normalDataFrame: DecodedFrame = {
  frame_id: 13,
  start_sample: 904591,
  end_sample: 904821,
  frame_type: "data",
  label: "0x43",
  value: 0x43,
  channel_values: [],
  protocol_markers: [],
};

test("i3c glitch mitigation hint detects incomplete SDR byte and parity errors", () => {
  const analyzer = makeI3cAnalyzer(0, 0);
  assert.deepEqual(i3cGlitchMitigationHintForFrame(analyzer, incompleteByteErrorFrame), {
    currentSclNs: 0,
    currentSdaNs: 0,
    suggestedSclNs: 10,
    suggestedSdaNs: 10,
    errorKind: "incomplete_byte",
  });
  assert.deepEqual(i3cGlitchMitigationHintForFrame(analyzer, parityErrorFrame), {
    currentSclNs: 0,
    currentSdaNs: 0,
    suggestedSclNs: 10,
    suggestedSdaNs: 10,
    errorKind: "parity",
  });
  assert.equal(i3cGlitchMitigationHintForFrame(analyzer, normalDataFrame), null);
});

test("non-I3C analyzers never emit I3C glitch mitigation hints", () => {
  const spi = createAnalyzerInstance("SPI", [], 0, "saleae_native");
  assert.equal(i3cGlitchMitigationHintForFrame(spi, incompleteByteErrorFrame), null);
  assert.equal(i3cBubbleHasGlitchErrorText("spi", "Error: repeated START before a complete SDR byte"), false);
  assert.equal(i3cBubbleHasGlitchErrorText("i3c", "Error: repeated START before a complete SDR byte"), true);
});

test("overlay banner triggers only when I3C has glitch errors and scl_glitch_filter_ns is 0", () => {
  const dirty = {
    ...makeI3cAnalyzer(0, 0),
    decodedDecodeSignature: "sig-1",
    decodedFrames: [normalDataFrame, incompleteByteErrorFrame, parityErrorFrame],
  };
  const banner = detectI3cGlitchHintBanner([dirty]);
  assert.ok(banner);
  assert.equal(banner.errorCount, 2);
  assert.equal(banner.suggestedSclNs, 10);
  assert.equal(banner.firstErrorFrameIndex, 7);
  assert.equal(banner.firstErrorStartSample, 8521648);

  const alreadyFiltered = { ...dirty, nativeOptions: { scl_glitch_filter_ns: 10, sda_glitch_filter_ns: 0 } };
  assert.equal(detectI3cGlitchHintBanner([alreadyFiltered]), null);

  const clean = { ...dirty, decodedFrames: [normalDataFrame] };
  assert.equal(detectI3cGlitchHintBanner([clean]), null);
});

test("glitch filter step helper progresses cleanly", () => {
  assert.equal(nextGlitchFilterStepNs(0), 10);
  assert.equal(nextGlitchFilterStepNs(10), 20);
  assert.equal(nextGlitchFilterStepNs(20), 40);
  assert.equal(nextGlitchFilterStepNs(40), 60);
  assert.equal(nextGlitchFilterStepNs(90), 100);
});
