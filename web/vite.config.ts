import { createHash } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { defineConfig, type Plugin } from "vite";

/** Writes a service worker that precaches every built file. */
function offline(): Plugin {
  return {
    name: "offline",
    apply: "build",
    closeBundle() {
      const dist = join(import.meta.dirname, "dist");
      const files = readdirSync(dist, { recursive: true, withFileTypes: true })
        .filter((f) => f.isFile() && f.name !== "sw.js")
        .map((f) => relative(dist, join(f.parentPath, f.name)).replaceAll("\\", "/"))
        .sort();
      const hash = createHash("sha256");
      for (const f of files) hash.update(f).update(readFileSync(join(dist, f)));
      const version = hash.digest("hex").slice(0, 12);
      const template = readFileSync(join(import.meta.dirname, "scripts/sw.js"), "utf8");
      writeFileSync(
        join(dist, "sw.js"),
        template
          .replace("__VERSION__", version)
          .replace("__FILES__", JSON.stringify(["./", ...files])),
      );
    },
  };
}

export default defineConfig({
  base: "./",
  build: { rollupOptions: { input: ["index.html", "how.html"].map((page) => join(import.meta.dirname, page)) } },
  plugins: [offline()],
});
