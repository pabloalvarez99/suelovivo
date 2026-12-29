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

// Layers and series tiles are published gzipped; the Worker inflates them.
function compress(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) compress(path);
    else if (entry.name !== "scene.json") {
      writeFileSync(`${path}.gz`, gzipSync(readFileSync(path), { level: 9 }));
      rmSync(path);
    }
  }
}

for (const [name, example] of [["demo", "demo_scene"], ["series", "demo_series"]]) {
  const out = `${pub}/data/${name}`;
  rmSync(out, { recursive: true, force: true });
  cargo("run", "--locked", "--release", "-p", "suelovivo-bindings", "--example", example, "--", out);
  compress(out);
}
