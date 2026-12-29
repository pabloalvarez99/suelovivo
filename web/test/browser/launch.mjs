// The browser the page tests drive.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Browsers are tied to this process: however it ends, the process group opened here goes with it.
// Nothing is looked for by name. SIGKILL of this process cannot be covered: nothing runs then.
const running = new Set();
// Windows has no process groups to signal: only the browser itself is killed there.
const grouped = process.platform !== "win32";
const sweep = () => running.forEach((end) => end());
process.on("exit", sweep);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  process.once(signal, () => {
    sweep();
    process.kill(process.pid, signal);
  });
}
function killGroup(child) {
  try {
    if (grouped) process.kill(-child.pid, "SIGKILL");
    else child.kill("SIGKILL");
  } catch {} // Already gone.
}

let next = 0;
const waiting = new Map();

export function cdp(socket, method, params = {}, sessionId) {
  const id = ++next;
  socket.send(JSON.stringify({ id, method, params, sessionId }));
  return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
}

/** Starts a browser on a new profile, with `preferences` already set. */
export async function launch(preferences) {
  const binary = [process.env.CHROME, "/usr/bin/chromium", "/usr/bin/google-chrome", "/usr/bin/chromium-browser"]
    .find((path) => path && existsSync(path));
  if (!binary) throw new Error("no Chromium or Chrome found: set CHROME to its path");
  const profile = mkdtempSync(join(tmpdir(), "suelovivo-"));
  if (preferences) {
    mkdirSync(join(profile, "Default"));
    writeFileSync(join(profile, "Default", "Preferences"), JSON.stringify(preferences));
  }
  const flags = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run"];
  if (process.env.CI) flags.push("--no-sandbox");
  // Its own process group, so that the helper processes die with it.
  const chrome = spawn(binary, [...flags, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], detached: grouped });
  const end = () => {
    killGroup(chrome);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
    } catch {}
  };
  running.add(end);
  chrome.once("exit", () => {
    end();
    running.delete(end);
  });
  const endpoint = await new Promise((resolve, reject) => {
    let log = "";
    chrome.stderr.on("data", (chunk) => {
      log += chunk;
      const found = log.match(/DevTools listening on (\S+)/);
      if (found) resolve(found[1]);
    });
    chrome.on("exit", () => reject(new Error(`Chromium exited: ${log}`)));
  });
  const socket = new WebSocket(endpoint);
  await new Promise((resolve) => socket.addEventListener("open", resolve));
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    const call = waiting.get(message.id);
    if (!call) return;
    waiting.delete(message.id);
    if (message.error) call.reject(new Error(message.error.message));
    else call.resolve(message.result);
  });
  const stop = async () => {
    socket.close();
    const gone = new Promise((resolve) => chrome.on("exit", resolve));
    killGroup(chrome);
    await gone;
  };
  return { socket, stop };
}
