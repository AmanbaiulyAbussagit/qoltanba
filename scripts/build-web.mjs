// node scripts/build-web.mjs
// Builds web/pkg from crates/wasm. Needs Rust with the wasm32-unknown-unknown target and wasm-bindgen 0.2.130.
// The paths of this computer are replaced by /qoltanba and /cargo, so the package does not tell where it was built.
import { execFileSync } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url)).replace(/[\\/]$/, "");
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), ".cargo");
const env = {
  ...process.env,
  CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS: [
    `--remap-path-prefix=${join(cargoHome, "registry", "src")}=/cargo/registry/src`,
    `--remap-path-prefix=${cargoHome}=/cargo`,
    `--remap-path-prefix=${root}=/qoltanba`,
  ].join(" "),
};
const run = (command, args) => execFileSync(command, args, { cwd: root, env, stdio: "inherit" });

run("cargo", ["build", "--release", "--locked", "--target", "wasm32-unknown-unknown", "-p", "qoltanba-wasm"]);
run("wasm-bindgen", ["--target", "web", "--out-dir", join("web", "pkg"), join("target", "wasm32-unknown-unknown", "release", "qoltanba_wasm.wasm")]);
