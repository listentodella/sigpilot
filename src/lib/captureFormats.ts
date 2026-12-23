export const COMPANION_EXPORT_FORMATS = ["none", "sal", "sr", "vcd"] as const;
export type CompanionExportFormat = (typeof COMPANION_EXPORT_FORMATS)[number];

export const COMPATIBLE_EXPORT_FORMATS = ["sal", "sr", "vcd"] as const;
export type CompatibleExportFormat = (typeof COMPATIBLE_EXPORT_FORMATS)[number];

export const CONVERT_TARGET_FORMATS = ["sigcap", "sal", "sr", "vcd"] as const;
export type ConvertTargetFormat = (typeof CONVERT_TARGET_FORMATS)[number];

export const OPEN_CAPTURE_EXTENSIONS = ["sigcap", "sal", "sr", "vcd", "pxl", "pxcap"] as const;
export const SAVE_CAPTURE_EXTENSIONS = ["sigcap", "sal", "sr", "vcd", "pxl"] as const;

export type SaveCaptureExtension = (typeof SAVE_CAPTURE_EXTENSIONS)[number];

const KNOWN_EXT_REGEX = /\.(sigcap|sal|sr|vcd|pxl|pxcap)$/i;

export function isCompanionExportFormat(value: unknown): value is CompanionExportFormat {
  return typeof value === "string" && (COMPANION_EXPORT_FORMATS as readonly string[]).includes(value);
}

export function isSaveCaptureExtension(value: string | undefined): value is SaveCaptureExtension {
  return Boolean(value && (SAVE_CAPTURE_EXTENSIONS as readonly string[]).includes(value));
}

export function captureExtensionFromPath(path: string | null | undefined): string | null {
  if (!path) return null;
  const match = KNOWN_EXT_REGEX.exec(path.trim());
  return match ? match[1].toLowerCase() : null;
}

export function fileNameFromPath(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/**
 * Strip a known capture extension from a session name or filename and append `.${extension}`.
 */
export function defaultSavePathFor(
  sessionName: string | null | undefined,
  extension: SaveCaptureExtension = "sigcap",
): string {
  const raw = (sessionName ?? "").trim();
  const stem = raw.replace(KNOWN_EXT_REGEX, "").trim() || "capture";
  return `${stem}.${extension}`;
}

/**
 * Compute a sibling file path in the same directory with the target extension.
 * Example: `/tmp/spi_boot.sigcap` + `"sal"` -> `/tmp/spi_boot.sal`.
 */
export function companionPathFor(sourcePath: string, targetFormat: ConvertTargetFormat): string {
  const trimmed = sourcePath.trim();
  if (!trimmed) return `capture.${targetFormat}`;
  if (KNOWN_EXT_REGEX.test(trimmed)) {
    return trimmed.replace(KNOWN_EXT_REGEX, `.${targetFormat}`);
  }
  return `${trimmed}.${targetFormat}`;
}

/**
 * Resolve the actual extension and normalized output path when the user picks a save path.
 * Defaults to `.sigcap` if the user omitted a known extension.
 */
export function normalizeSaveOutputPath(
  path: string,
  fallbackExtension: SaveCaptureExtension = "sigcap",
): { extension: SaveCaptureExtension; outputPath: string } {
  const lastSegment = fileNameFromPath(path);
  const dotIdx = lastSegment.lastIndexOf(".");
  const requestedExtension = dotIdx > 0 ? lastSegment.slice(dotIdx + 1).toLowerCase() : undefined;
  if (isSaveCaptureExtension(requestedExtension)) {
    return { extension: requestedExtension, outputPath: path };
  }
  return {
    extension: fallbackExtension,
    outputPath: `${path}.${fallbackExtension}`,
  };
}
