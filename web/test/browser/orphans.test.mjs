// A script that ends without closing its browser, by itself, by an error or by a signal, leaves none.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

/** Processes whose command line names a file under `folder`. */
const alive = (folder) =>
  execFileSync("ps", ["-A", "-ww", "-o", "args="], { encoding: "utf8", maxBuffer: 16e6 }).split("\n").filter((line) => line.includes(folder + "/")).length;

// Windows has no SIGTERM to catch and no `ps`.
const skip = process.platform === "win32" && "POSIX processes only";
for (const [how, end, signal] of [
  ["a script that exits without closing", "process.exit(0)", undefined],
  ["a script that throws", "throw new Error('on purpose')", undefined],
  ["a script stopped with SIGTERM", "setInterval(() => {}, 1000)", "SIGTERM"],
  ["a script stopped with SIGINT", "setInterval(() => {}, 1000)", "SIGINT"],
]) {
  test(`no browser is left by ${how}`, { timeout: 60_000, skip }, async () => {
    const folder = mkdtempSync(join(tmpdir(), "orphan-"));
    const code = `const { launch } = await import(${JSON.stringify(new URL("./launch.mjs", import.meta.url).href)});
      await launch();
      console.log("ready");
      ${signal ? end : `process.stdin.once("data", () => { ${end}; });`}`;
    const child = spawn(process.execPath, ["--input-type=module", "-e", code], { env: { ...process.env, TMPDIR: folder }, stdio: ["pipe", "pipe", "ignore"] });
    const gone = new Promise((resolve) => child.once("exit", resolve));
    await Promise.race([new Promise((resolve) => child.stdout.once("data", resolve)), gone]);
    const seen = alive(folder);
    if (signal) child.kill(signal);
    else child.stdin.write("go\n");
    await gone;
    for (let i = 0; i < 100 && alive(folder); i++) await new Promise((resolve) => setTimeout(resolve, 100));
    const left = alive(folder);
    rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
    assert.ok(seen > 0, "the browser was never seen, so finding none would prove nothing");
    assert.equal(left, 0);
  });
}
