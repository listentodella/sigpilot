import assert from "node:assert/strict";
import test from "node:test";
import {
  captureExtensionFromPath,
  companionPathFor,
  defaultSavePathFor,
  fileNameFromPath,
  normalizeSaveOutputPath,
  OPEN_CAPTURE_EXTENSIONS,
} from "../src/lib/captureFormats.ts";
import { DEFAULT_UI_PREFERENCES, normalizeUiPreferences } from "../src/lib/preferences.ts";

test("defaultSavePathFor defaults to .sigcap and strips existing capture extensions", () => {
  assert.equal(defaultSavePathFor("spi_boot"), "spi_boot.sigcap");
  assert.equal(defaultSavePathFor("spi_boot.sal"), "spi_boot.sigcap");
  assert.equal(defaultSavePathFor("trace.vcd"), "trace.sigcap");
  assert.equal(defaultSavePathFor("capture.sr", "sal"), "capture.sal");
  assert.equal(defaultSavePathFor(""), "capture.sigcap");
});

test("companionPathFor derives sibling paths in the same directory across POSIX and Windows paths", () => {
  assert.equal(companionPathFor("/tmp/run1/bus.sigcap", "sal"), "/tmp/run1/bus.sal");
  assert.equal(companionPathFor("/tmp/run1/bus.sigcap", "sr"), "/tmp/run1/bus.sr");
  assert.equal(companionPathFor("/tmp/run1/bus.sigcap", "vcd"), "/tmp/run1/bus.vcd");
  assert.equal(companionPathFor("C:\\captures\\demo.sal", "sigcap"), "C:\\captures\\demo.sigcap");
  assert.equal(companionPathFor("/tmp/noext", "sal"), "/tmp/noext.sal");
});

test("normalizeSaveOutputPath defaults to .sigcap when extension is omitted or unknown", () => {
  assert.deepEqual(normalizeSaveOutputPath("/tmp/foo"), {
    extension: "sigcap",
    outputPath: "/tmp/foo.sigcap",
  });
  assert.deepEqual(normalizeSaveOutputPath("/tmp/foo.v1"), {
    extension: "sigcap",
    outputPath: "/tmp/foo.v1.sigcap",
  });
  assert.deepEqual(normalizeSaveOutputPath("/tmp/foo.sal"), {
    extension: "sal",
    outputPath: "/tmp/foo.sal",
  });
  assert.deepEqual(normalizeSaveOutputPath("/tmp/foo.pxl"), {
    extension: "pxl",
    outputPath: "/tmp/foo.pxl",
  });
});

test("captureExtensionFromPath and fileNameFromPath support all 6 capture formats", () => {
  assert.deepEqual([...OPEN_CAPTURE_EXTENSIONS], ["sigcap", "sal", "sr", "vcd", "pxl", "pxcap"]);
  assert.equal(captureExtensionFromPath("/a/b/test.SR"), "sr");
  assert.equal(captureExtensionFromPath("C:\\dir\\wave.vcd"), "vcd");
  assert.equal(captureExtensionFromPath("/a/b/readme.txt"), null);
  assert.equal(fileNameFromPath("/a/b/test.sigcap"), "test.sigcap");
  assert.equal(fileNameFromPath("C:\\dir\\test.sal"), "test.sal");
});

test("UiPreferences companionExportFormat defaults to none and validates values", () => {
  assert.equal(DEFAULT_UI_PREFERENCES.companionExportFormat, "none");
  assert.equal(normalizeUiPreferences({ companionExportFormat: "sal" }).companionExportFormat, "sal");
  assert.equal(normalizeUiPreferences({ companionExportFormat: "sr" }).companionExportFormat, "sr");
  assert.equal(normalizeUiPreferences({ companionExportFormat: "vcd" }).companionExportFormat, "vcd");
  assert.equal(normalizeUiPreferences({ companionExportFormat: "invalid" }).companionExportFormat, "none");
});
