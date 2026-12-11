import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { AnalyzerLibraryChoice } from "../components/AnalyzerLibraryMenu";
import type {
  AnalyzerFrameTableWindow,
  AnalyzerRenderResult,
  DecoderBackendKind,
  SigrokDecoderCatalogItem,
} from "./api";
import {
  analyzerChannelRoles,
  analyzerDecodeSettings,
  createAnalyzerInstance,
  type UiAnalyzerInstance,
} from "./analyzers";
import { remoteId, remoteJson, RemoteError, sessionPath } from "./remote";
import type { CaptureRef } from "./workbench";
import type { TFunction } from "i18next";

export const MAX_REMOTE_ANALYZERS = 4;
const MAX_TRACKS = 32;
const PAGE_ROWS = 100;

interface CatalogEntry {
  id: string;
  name: string;
  backend: DecoderBackendKind;
  native: SigrokDecoderCatalogItem | null;
}

export type RemoteAnalyzerChoice = AnalyzerLibraryChoice & { entry: CatalogEntry };
export type RemoteAnalyzer = UiAnalyzerInstance & { remoteCatalogId: string };

interface AnalysisResult extends AnalyzerFrameTableWindow {
  errors: Record<string, string>;
}

function analyzerSpec(analyzer: UiAnalyzerInstance) {
  if (!("remoteCatalogId" in analyzer)) throw new Error("Missing host analyzer catalog entry");
  const settings = analyzer.nativeCatalogForm
    ? { channels: analyzer.nativeChannels, options: analyzer.nativeOptions }
    : analyzerDecodeSettings(analyzer)?.settings;
  return { id: analyzer.id, catalog_id: analyzer.remoteCatalogId, display_radix: analyzer.displayRadix, settings };
}

function useAnalysisRequest<T>(
  path: string | null,
  body: unknown,
  debounce: number,
  onUnauthorized: (error: unknown) => void,
  refreshKey = 0,
) {
  const [revision, setRevision] = useState(0);
  const requestKey = path ? JSON.stringify([path, body, revision, refreshKey]) : "";
  const request = useMemo(() => path ? { path, body } : null, [requestKey]);
  const [response, setResponse] = useState<{ request: typeof request; value?: T; error?: string }>();
  useEffect(() => {
    if (!request) return;
    const abort = new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    async function read(attempt: number) {
      if (!request || abort.signal.aborted) return;
      try {
        const value = await remoteJson<T>(request.path, request.body, abort.signal);
        if (!abort.signal.aborted) setResponse({ request, value });
      } catch (error) {
        if (abort.signal.aborted) return;
        if (error instanceof RemoteError && error.status === 429 && attempt < 24) {
          timer = setTimeout(() => void read(attempt + 1), Math.min(1500, 180 * (attempt + 1)) + Math.random() * 120);
          return;
        }
        if (error instanceof RemoteError && error.status === 401) onUnauthorized(error);
        setResponse({ request, error: error instanceof Error ? error.message : String(error) });
      }
    }
    timer = setTimeout(() => void read(0), debounce);
    return () => {
      abort.abort();
      clearTimeout(timer);
    };
  }, [request, debounce, onUnauthorized]);
  const current = response?.request === request ? response : undefined;
  return {
    value: current?.value,
    error: current?.error,
    loading: request !== null && !current,
    retry: () => setRevision((value) => value + 1),
  };
}

export function useRemoteAnalyzerCatalog(connected: boolean, onUnauthorized: (error: unknown) => void) {
  const { t } = useTranslation("remote");
  const catalog = useAnalysisRequest<CatalogEntry[]>(connected ? "/analyzers/catalog" : null, undefined, 0, onUnauthorized);
  const choices = useMemo<RemoteAnalyzerChoice[]>(() => (catalog.value ?? []).map((entry) => ({
    entry,
    name: entry.name,
    backend: entry.backend,
    source: entry.backend === "saleae_native" ? "Saleae Native" : entry.backend === "sigrok_native" ? "Sigrok Native" : t("builtinAnalyzers"),
    catalogItem: entry.native ?? undefined,
    runnerStatus: entry.native?.runner_status,
  })), [catalog.value, t]);
  return { choices, loading: catalog.loading, error: catalog.error, retry: catalog.retry };
}

export function useRemoteAnalyzerTracks({
  capture, analyzers, start, samples, total, width, revision, onUnauthorized,
}: {
  capture: CaptureRef | null;
  analyzers: UiAnalyzerInstance[];
  start: number;
  samples: number;
  total: number;
  width: number;
  revision: number;
  onUnauthorized: (error: unknown) => void;
}) {
  const body = useMemo(() => {
    const start_sample = Math.min(Math.floor(start), Math.max(0, total - 1));
    return {
      capture,
      analyzers: analyzers.map(analyzerSpec),
      window: {
        start_sample,
        sample_count: Math.min(Math.ceil(samples), total - start_sample),
        pixels: Math.max(1, Math.min(4096, Math.round(width))),
      },
    };
  }, [capture, analyzers, start, samples, total, width]);
  return useAnalysisRequest<AnalyzerRenderResult[]>(
    capture && total > 0 && analyzers.length ? sessionPath(capture.session_id, "analysis/tracks") : null,
    body, 110, onUnauthorized, revision,
  );
}

export function withNativePrimary<T extends UiAnalyzerInstance>(analyzer: T): T {
  if (!analyzer.nativeCatalogForm) return analyzer;
  const channels = analyzer.nativeCatalogChannels ?? [];
  const preferred = analyzer.nativeDecoderId === "i2s"
    ? channels.find((channel) => /^(data|sd)$/i.test(channel.id))
    : undefined;
  const primary = (preferred && analyzer.nativeChannels[preferred.id])
    ?? channels.map((channel) => analyzer.nativeChannels[channel.id]).find((channel) => channel != null)
    ?? 0;
  return { ...analyzer, channel: primary, nativePrimaryChannel: primary };
}

export function makeRemoteAnalyzer({ entry }: RemoteAnalyzerChoice, analyzers: UiAnalyzerInstance[], channels: number[], sampleRate: number): RemoteAnalyzer {
  const analyzer = createAnalyzerInstance(entry.name, analyzers, channels[0], entry.backend, entry.native);
  const required = analyzer.nativeCatalogChannels?.filter((channel) => channel.required) ?? [];
  return withNativePrimary({
    ...analyzer,
    id: remoteId(),
    remoteCatalogId: entry.id,
    nativeDecoderId: entry.native?.id ?? analyzer.nativeDecoderId,
    nativeCatalogForm: Boolean(entry.native),
    nativeChannels: Object.fromEntries((analyzer.nativeCatalogChannels ?? []).map((channel) => [
      channel.id, channel.required ? channels[required.indexOf(channel)] ?? null : null,
    ])),
    baudRate: Math.min(115200, Math.max(1, Math.floor(sampleRate / 2))),
    i2cSdaChannel: channels[0] ?? 0,
    i2cSclChannel: channels[1] ?? 1,
    spiClockChannel: channels[1] ?? null,
    spiMosiChannel: channels[0] ?? null,
    spiMisoChannel: channels[2] ?? null,
  });
}

export function validateRemoteAnalyzer(analyzer: UiAnalyzerInstance, analyzers: UiAnalyzerInstance[], channels: number[], sampleRate: number, t: TFunction<"remote">) {
  const roles = analyzerChannelRoles(withNativePrimary(analyzer));
  if (roles.some((role) => !channels.includes(role.channel))) return t("analysisChannels");
  const otherTracks = analyzers.filter((item) => item.id !== analyzer.id)
    .reduce((count, item) => count + analyzerChannelRoles(item).length, 0);
  if (roles.length + otherTracks > MAX_TRACKS) return t("analysisTrackLimit", { count: MAX_TRACKS });
  if (!analyzer.nativeCatalogForm && analyzer.type === "Async Serial" &&
      (!Number.isInteger(analyzer.baudRate) || analyzer.baudRate > Math.floor(sampleRate / 2) || !Number.isInteger(analyzer.uartDataBits))) {
    return t("analysisBaudRate");
  }
  if (!analyzer.nativeCatalogForm && analyzer.type === "SPI" && !Number.isInteger(analyzer.spiBitsPerTransfer)) return t("analysisInteger");
  if (analyzer.nativeCatalogOptions?.some((option) => {
    const value = analyzer.nativeOptions[option.id];
    return !option.values.length && typeof value === "number" &&
      (Math.abs(value) > 2147483647 || (!/^(d|double|float)$/.test(option.valueType ?? "") && !Number.isInteger(value)));
  })) return t("analysisInteger");
  return "";
}

export async function readRemoteAnalyzerWindow(capture: CaptureRef, analyzers: UiAnalyzerInstance[], query: string, start: number, end: number, signal: AbortSignal): Promise<AnalyzerFrameTableWindow> {
  const specs = analyzers.map(analyzerSpec);
  const rows: AnalyzerFrameTableWindow["rows"] = [];
  let page: AnalysisResult;
  do {
    for (let attempt = 0; ; attempt += 1) {
      try {
        page = await remoteJson<AnalysisResult>(sessionPath(capture.session_id, "analysis/results"), {
          capture, analyzers: specs, query, start, end: Math.min(end, start + PAGE_ROWS),
        }, signal);
        break;
      } catch (error) {
        if (!(error instanceof RemoteError) || error.status !== 429 || attempt === 12 || signal.aborted) throw error;
        await new Promise((resolve) => setTimeout(resolve, Math.min(800, 120 * (attempt + 1))));
      }
    }
    rows.push(...page.rows);
    if (!page.rows.length) break;
    start += page.rows.length;
  } while (start < Math.min(end, page.row_count));
  return { roles: page.roles, row_count: page.row_count, rows };
}
