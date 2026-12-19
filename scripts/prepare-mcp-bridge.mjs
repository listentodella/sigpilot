// Prepare bundled Tauri sidecars (MCP stdio bridge + headless CLI) for the same target as Tauri.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, chmodSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
if (args.length !== 2 || args[0] !== "--profile" || !["dev", "release"].includes(args[1])) {
  throw new Error("usage: prepare-mcp-bridge.mjs --profile dev|release");
}
const release = args[1] === "release";
const cargo = process.env.CARGO || "cargo";
const target =
  process.env.TAURI_ENV_TARGET_TRIPLE ||
  process.env.CARGO_BUILD_TARGET ||
  execFileSync("rustc", ["-vV"], { encoding: "utf8" })
    .split("\n")
    .find((line) => line.startsWith("host: "))
    ?.slice(6);
if (!target || !/^[a-zA-Z0-9_-]+$/.test(target)) {
  throw new Error("Cannot determine the Tauri target triple");
}
const explicitTarget = process.env.TAURI_ENV_TARGET_TRIPLE || process.env.CARGO_BUILD_TARGET;

const sidecars = [
  { pkg: "sigpilot-mcp", bin: "sigpilot-mcp-bridge" },
  { pkg: "sigpilot-cli", bin: "sigpilot" },
];

const cargoArgs = ["build", "--locked"];
for (const sidecar of sidecars) {
  cargoArgs.push("-p", sidecar.pkg, "--bin", sidecar.bin);
}
if (release) cargoArgs.push("--release");
if (explicitTarget) cargoArgs.push("--target", target);

execFileSync(cargo, cargoArgs, { cwd: root, stdio: "inherit" });

const suffix = target.includes("windows") ? ".exe" : "";
const targetDir = resolve(root, process.env.CARGO_TARGET_DIR || "target");
const directory = join(root, "src-tauri", "binaries");
mkdirSync(directory, { recursive: true });

for (const sidecar of sidecars) {
  const source = join(
    targetDir,
    ...(explicitTarget ? [target] : []),
    release ? "release" : "debug",
    `${sidecar.bin}${suffix}`
  );
  const destination = join(directory, `${sidecar.bin}-${target}${suffix}`);
  copyFileSync(source, destination);
  if (!suffix) chmodSync(destination, 0o755);
  console.log(`Sidecar prepared: ${destination}`);
}
