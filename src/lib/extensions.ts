import { migrateLegacyKey } from "./legacyStorage.ts";

export type UiExtensionSource = "BuiltIn" | "Local" | "Marketplace";
export type UiExtensionFeatureType = "HighLevelAnalyzer" | "DigitalMeasurement" | "AnalogMeasurement";

export interface UiExtensionFeature {
  entryPoint: string;
  metrics?: Record<string, { name: string; notation?: string; units?: string }>;
  type: UiExtensionFeatureType;
}

export interface UiExtensionManifest {
  apiVersion: string;
  author: string;
  description?: string;
  extensions: Record<string, UiExtensionFeature>;
  name: string;
  version: string;
}

export interface UiExtensionRecord {
  canUpdate: boolean;
  enabled: boolean;
  id: string;
  installed: boolean;
  localPath?: string;
  /** Runtime-only flag set when a stored local extension path no longer exists on this host. */
  missingOnDisk?: boolean;
  manifest: UiExtensionManifest;
  marketplaceId?: number;
  readme?: string;
  repository?: string;
  source: UiExtensionSource;
}

export interface UiExtensionTemplateRequest {
  author: string;
  description: string;
  name: string;
  path: string;
  type: UiExtensionFeatureType;
}

export interface UiExtensionPackage {
  manifest: UiExtensionManifest;
  path: string;
  readme?: string;
}

const EXTENSIONS_STORAGE_KEY = "sigpilot.extensions.v1";
const LEGACY_EXTENSIONS_STORAGE_KEY = "pxlogic.extensions.v1";

const builtInExtensions: UiExtensionRecord[] = [
  {
    canUpdate: false,
    enabled: true,
    id: "builtin-clock-statistics",
    installed: true,
    manifest: {
      apiVersion: "1.0.0",
      author: "SigPilot",
      description: "Measures frequency, period, duty cycle, and pulse widths for digital clocks.",
      extensions: {
        "Clock Statistics": {
          entryPoint: "ClockStatistics.ClockStatistics",
          type: "DigitalMeasurement",
        },
      },
      name: "Clock Statistics",
      version: "1.0.0",
    },
    readme:
      "# Clock Statistics\n\nBuilt-in digital measurements for clock frequency, period, duty cycle, and pulse width.",
    source: "BuiltIn",
  },
  {
    canUpdate: false,
    enabled: true,
    id: "builtin-voltage-statistics",
    installed: true,
    manifest: {
      apiVersion: "1.0.0",
      author: "SigPilot",
      description: "Provides common voltage statistics for analog captures.",
      extensions: {
        "Voltage Statistics": {
          entryPoint: "VoltageStatistics.VoltageStatistics",
          type: "AnalogMeasurement",
        },
      },
      name: "Voltage Statistics",
      version: "1.0.0",
    },
    readme: "# Voltage Statistics\n\nBuilt-in analog measurements for minimum, maximum, average, and RMS voltage.",
    source: "BuiltIn",
  },
];

export function defaultUiExtensions(): UiExtensionRecord[] {
  return builtInExtensions.map(cloneExtension);
}

export function loadUiExtensions(): UiExtensionRecord[] {
  if (typeof window === "undefined") return defaultUiExtensions();
  try {
    migrateLegacyKey(window.localStorage, EXTENSIONS_STORAGE_KEY, LEGACY_EXTENSIONS_STORAGE_KEY);
    const stored = window.localStorage.getItem(EXTENSIONS_STORAGE_KEY);
    if (!stored) return defaultUiExtensions();
    const parsed = JSON.parse(stored) as UiExtensionRecord[];
    if (!Array.isArray(parsed)) return defaultUiExtensions();
    const records = parsed.filter(isUiExtensionRecord).map(cloneExtension);
    return records.length > 0 ? records : defaultUiExtensions();
  } catch {
    return defaultUiExtensions();
  }
}

export function saveUiExtensions(extensions: UiExtensionRecord[]) {
  if (typeof window === "undefined") return;
  const serializable = extensions.map(({ missingOnDisk: _missingOnDisk, ...rest }) => rest);
  window.localStorage.setItem(EXTENSIONS_STORAGE_KEY, JSON.stringify(serializable));
}

export function isLikelyRemoteLeakedExtensionPath(path: string, platformHint?: string): boolean {
  const trimmed = path.trim();
  if (!trimmed) return true;
  // Remote host HLAs are served from `<user_data_dir>/hlas/<name>/extension.json`.
  // If such a stored path does not exist on the local machine, it was leaked from another host
  // (or uninstalled from the local HLA store) and should be pruned automatically.
  if (/(?:^|[\\/])sigpilot[\\/]hlas[\\/]/i.test(trimmed)) return true;
  const platform = (platformHint ?? (typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "")).toLowerCase();
  const isWindowsPath = /^[a-z]:[\\/]/i.test(trimmed) || trimmed.startsWith("\\\\");
  const isPosixPath = trimmed.startsWith("/");
  if (platform.includes("win")) {
    return isPosixPath;
  }
  if (platform.includes("mac")) {
    return isWindowsPath || trimmed.startsWith("/home/");
  }
  if (platform.includes("linux")) {
    return isWindowsPath || trimmed.startsWith("/Users/");
  }
  return false;
}

export function reconcileLocalExtensionPaths(
  extensions: UiExtensionRecord[],
  existingPaths: Iterable<string>,
  platformHint?: string,
): UiExtensionRecord[] {
  const existing = new Set(existingPaths);
  const next: UiExtensionRecord[] = [];
  for (const extension of extensions) {
    if (extension.source !== "Local" || !extension.localPath) {
      next.push(extension);
      continue;
    }
    if (existing.has(extension.localPath)) {
      next.push(extension.missingOnDisk ? { ...extension, missingOnDisk: false } : extension);
      continue;
    }
    if (isLikelyRemoteLeakedExtensionPath(extension.localPath, platformHint)) {
      continue;
    }
    next.push({ ...extension, missingOnDisk: true });
  }
  return next;
}

export function mergeDiscoveredLocalExtensions(
  current: UiExtensionRecord[],
  packages: UiExtensionPackage[],
): UiExtensionRecord[] {
  if (packages.length === 0) return current;
  const byPath = new Map<string, UiExtensionRecord>();
  for (const item of current) {
    if (item.localPath) byPath.set(item.localPath, item);
  }
  let changed = false;
  const updated = [...current];
  for (const pkg of packages) {
    const existing = byPath.get(pkg.path);
    if (existing) {
      const idx = updated.findIndex((item) => item.id === existing.id);
      if (idx >= 0 && existing.missingOnDisk) {
        updated[idx] = { ...existing, manifest: pkg.manifest, readme: pkg.readme, missingOnDisk: false };
        changed = true;
      }
      continue;
    }
    const record = extensionRecordFromPackage(pkg);
    if (!updated.some((item) => item.id === record.id)) {
      updated.push(record);
      changed = true;
    }
  }
  return changed ? updated : current;
}

export function extensionRecordFromPackage(extensionPackage: UiExtensionPackage): UiExtensionRecord {
  return {
    canUpdate: false,
    enabled: true,
    id: `local-${extensionPackage.path}`,
    installed: true,
    localPath: extensionPackage.path,
    manifest: extensionPackage.manifest,
    readme: extensionPackage.readme,
    source: "Local",
  };
}

export function sortUiExtensions(extensions: UiExtensionRecord[]) {
  const sourceOrder: Record<UiExtensionSource, number> = {
    Local: 0,
    BuiltIn: 1,
    Marketplace: 2,
  };
  return [...extensions].sort((left, right) => {
    const leftInstalled = left.source === "Marketplace" && left.installed ? 0 : 1;
    const rightInstalled = right.source === "Marketplace" && right.installed ? 0 : 1;
    return (
      sourceOrder[left.source] - sourceOrder[right.source] ||
      leftInstalled - rightInstalled ||
      left.manifest.name.localeCompare(right.manifest.name, undefined, { sensitivity: "base" })
    );
  });
}

export function extensionFeatureLabel(type: UiExtensionFeatureType) {
  if (type === "HighLevelAnalyzer") return "High Level Analyzer";
  if (type === "DigitalMeasurement") return "Digital Measurement";
  return "Analog Measurement";
}

function cloneExtension(extension: UiExtensionRecord): UiExtensionRecord {
  return {
    ...extension,
    manifest: {
      ...extension.manifest,
      extensions: Object.fromEntries(
        Object.entries(extension.manifest.extensions).map(([name, feature]) => [
          name,
          {
            ...feature,
            metrics: feature.metrics
              ? Object.fromEntries(Object.entries(feature.metrics).map(([key, metric]) => [key, { ...metric }]))
              : undefined,
          },
        ]),
      ),
    },
  };
}

function isUiExtensionRecord(value: unknown): value is UiExtensionRecord {
  if (!value || typeof value !== "object") return false;
  const record = value as Partial<UiExtensionRecord>;
  return (
    typeof record.id === "string" &&
    typeof record.installed === "boolean" &&
    typeof record.enabled === "boolean" &&
    Boolean(record.manifest) &&
    typeof record.manifest?.name === "string" &&
    (record.source === "BuiltIn" || record.source === "Local" || record.source === "Marketplace")
  );
}

/** Runnable HLA choices keep the manifest/entry point as their identity. */
export function extensionAnalyzerChoices(extensions: UiExtensionRecord[], source = "Extension") {
  return extensions.filter((extension) => extension.installed && extension.enabled && extension.localPath && !extension.missingOnDisk)
    .flatMap((extension) => Object.entries(extension.manifest.extensions)
      .filter(([, feature]) => feature.type === "HighLevelAnalyzer")
      .map(([name, feature]) => {
        const cleaned = extension.localPath!.replace(/[\\/]+$/, "");
        return {
          name,
          backend: "saleae_native" as const,
          source,
          description: extension.manifest.description,
          hla: {
            manifestPath: cleaned.endsWith(".json") ? cleaned : `${cleaned}/extension.json`,
            entryPoint: feature.entryPoint,
          },
        };
      }));
}
