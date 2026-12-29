// Builds the WASM module and the demo scene into public/.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const root = fileURLToPath(new URL("../..", import.meta.url));
const pub = fileURLToPath(new URL("../public", import.meta.url));
const target = process.env.CARGO_TARGET_DIR ?? `${root}/target`;
const cargo = (...args) => execFileSync("cargo", args, { cwd: root, stdio: "inherit" });

cargo("build", "--locked", "--release", "-p", "suelovivo-bindings", "--lib", "--target", "wasm32-unknown-unknown");
mkdirSync(pub, { recursive: true });
copyFileSync(`${target}/wasm32-unknown-unknown/release/suelovivo_bindings.wasm`, `${pub}/suelovivo.wasm`);

const demo = `${pub}/data/demo`;
rmSync(demo, { recursive: true, force: true });
cargo("run", "--locked", "--release", "-p", "suelovivo-bindings", "--example", "demo_scene", "--", demo);
// Layers are published gzipped; the Worker inflates them.
for (const name of readdirSync(demo)) {
  if (name === "scene.json") continue;
  writeFileSync(`${demo}/${name}.gz`, gzipSync(readFileSync(`${demo}/${name}`), { level: 9 }));
  rmSync(`${demo}/${name}`);
}
