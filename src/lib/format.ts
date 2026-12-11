export function formatRate(rate: number): string {
  if (rate >= 1_000_000_000) return `${trim(rate / 1_000_000_000)} GHz`;
  if (rate >= 1_000_000) return `${trim(rate / 1_000_000)} MHz`;
  if (rate >= 1_000) return `${trim(rate / 1_000)} kHz`;
  return `${rate} Hz`;
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${trim(bytes / (1024 * 1024))} MiB`;
  if (bytes >= 1024) return `${trim(bytes / 1024)} KiB`;
  return `${bytes} B`;
}

export function formatSamples(samples: number): string {
  if (samples >= 1_000_000) return `${trim(samples / 1_000_000)} MS`;
  if (samples >= 1_000) return `${trim(samples / 1_000)} kS`;
  return `${samples} S`;
}

export function formatSeconds(value: number) {
  const absolute = Math.abs(value);
  if (absolute >= 1) return `${trimNumber(value)} s`;
  if (absolute >= 1e-3) return `${trimNumber(value * 1e3)} ms`;
  if (absolute >= 1e-6) return `${trimNumber(value * 1e6)} us`;
  return `${trimNumber(value * 1e9)} ns`;
}

export function trimNumber(value: number) {
  if (!Number.isFinite(value)) return "-";
  if (Number.isInteger(value)) return String(value);
  return value.toFixed(3).replace(/0+$/, "").replace(/\.$/, "");
}

function trim(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(2).replace(/0+$/, "").replace(/\.$/, "");
}
