import { openScene, type Scene } from "./open.ts";
import type { Mode, Request, Response } from "./scene.ts";

const send = (message: Response, transfer: Transferable[] = []) => postMessage(message, { transfer });

/** The scene asked for last: what stops its downloads, and the scene once it is complete. */
let current: { id: number; stop: AbortController; scene?: Scene } | undefined;

function draw(id: number, scene: Scene, mode: Mode | "relief"): void {
  const picture = scene.draw(mode);
  send({ type: mode === "relief" ? "relief" : "pixels", id, ...picture }, [picture.rgba]);
}

async function load({ url, mode, id }: Extract<Request, { type: "load" }>): Promise<void> {
  current?.stop.abort();
  const mine: NonNullable<typeof current> = (current = { id, stop: new AbortController() });
  try {
    const scene = await openScene(url, mine.stop.signal);
    if (current !== mine) return;
    if ("refused" in scene) return send({ type: "refused", id, message: scene.refused });
    mine.scene = scene;
    send({ type: "scene", id, manifest: scene.manifest, rangeMm: scene.rangeMm, marginMm: scene.marginMm });
    draw(id, scene, "relief");
    draw(id, scene, mode);
  } catch (error) {
    // Whatever else was on its way for it is no use now.
    mine.stop.abort();
    if (current === mine) send({ type: "error", id, message: String(error) });
  }
}

addEventListener("message", ({ data: request }: MessageEvent<Request>) => {
  if (request.type === "load") return void load(request);
  const { id, scene } = current ?? {};
  // Meant for a scene that is not the one here, or not complete.
  if (id !== request.id || !scene) return;
  try {
    if (request.type === "mode") draw(request.id, scene, request.mode);
    else send({ type: "reading", id: request.id, x: request.x, y: request.y, reading: scene.read(request.x, request.y) });
  } catch (error) {
    send({ type: "error", id: request.id, message: String(error) });
  }
});
