import assert from "node:assert/strict";
import test from "node:test";
import {
  ANALYZER_MARKER_MAXIMUM_RESULTS,
  mergeSortedSamples,
  nearestSortedSample,
  visibleAnalyzerMarkerSamples,
  visibleAnalyzerProtocolMarkers,
} from "../src/lib/analyzerMarkers.ts";

test("dense analyzer edges are omitted instead of sampled into arrows", () => {
  const edges = Array.from({ length: 100 }, (_, index) => index * 10);
  assert.deepEqual(visibleAnalyzerMarkerSamples(edges, 0, 1_000, 1_000), []);
});

test("isolated analyzer edges remain visible", () => {
  assert.deepEqual(
    visibleAnalyzerMarkerSamples([10, 100, 200, 290], 0, 300, 300),
    [10, 100, 200, 290],
  );
});

test("offscreen neighbors suppress markers near a viewport edge", () => {
  assert.deepEqual(visibleAnalyzerMarkerSamples([95, 100, 200], 100, 100, 100), [200]);
});

test("analyzer marker count retains Logic 2's upper bound", () => {
  const edges = Array.from({ length: 500 }, (_, index) => index * 20);
  assert.equal(
    visibleAnalyzerMarkerSamples(edges, 0, 10_000, 10_000).length,
    ANALYZER_MARKER_MAXIMUM_RESULTS,
  );
});

test("merged protocol edge samples are sorted and deduplicated", () => {
  assert.deepEqual(mergeSortedSamples([10, 30, 50], [20, 30, 60]), [10, 20, 30, 50, 60]);
  assert.deepEqual(mergeSortedSamples([], [20]), [20]);
});

test("nearest protocol marker edge uses binary-search neighbors", () => {
  assert.equal(nearestSortedSample([10, 30, 50], 26), 30);
  assert.equal(nearestSortedSample([10, 30, 50], 41), 50);
  assert.equal(nearestSortedSample([], 41), null);
});

test("I3C semantic markers remain visible even adjacent to dense bit markers", () => {
  const markers = [
    { sample: 100, kind: "i3c_hdr_enter" as const },
    { sample: 102, kind: "one" as const },
    { sample: 104, kind: "zero" as const },
    { sample: 106, kind: "i3c_ibi_ack" as const },
    { sample: 108, kind: "i3c_restart" as const },
  ];
  assert.deepEqual(visibleAnalyzerProtocolMarkers(markers, 0, 1_000, 1_000), [
    { sample: 100, kind: "i3c_hdr_enter" },
    { sample: 106, kind: "i3c_ibi_ack" },
    { sample: 108, kind: "i3c_restart" },
  ]);
});

test("I3C T-bit markers stay low-priority when crowded and show up once zoomed in", () => {
  const markers = [
    { sample: 100, kind: "start" as const },
    { sample: 110, kind: "i3c_tbit_0" as const },
    { sample: 120, kind: "i3c_tbit_continue" as const },
    { sample: 128, kind: "i3c_tbit_abort" as const },
    { sample: 132, kind: "i3c_restart" as const },
    { sample: 200, kind: "i3c_tbit_1" as const },
    { sample: 260, kind: "i3c_tbit_end" as const },
    { sample: 300, kind: "stop" as const },
  ];
  // 1 sample = 1 px: crowded T-bits (< 22 px gap) hide while priority markers stay.
  assert.deepEqual(visibleAnalyzerProtocolMarkers(markers, 0, 1_000, 1_000), [
    { sample: 100, kind: "start" },
    { sample: 132, kind: "i3c_restart" },
    { sample: 200, kind: "i3c_tbit_1" },
    { sample: 260, kind: "i3c_tbit_end" },
    { sample: 300, kind: "stop" },
  ]);
  // Zoomed in (1 sample = 6 px -> min gap 4 samples = 24 px >= 22 px): all T-bits appear cleanly.
  assert.deepEqual(visibleAnalyzerProtocolMarkers(markers, 90, 100, 600), [
    { sample: 100, kind: "start" },
    { sample: 110, kind: "i3c_tbit_0" },
    { sample: 120, kind: "i3c_tbit_continue" },
    { sample: 128, kind: "i3c_tbit_abort" },
    { sample: 132, kind: "i3c_restart" },
  ]);
});
