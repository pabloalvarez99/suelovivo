import { refusal } from "./gate";
import { LAYERS, type Manifest, type Mode, type Request, type Response } from "./scene";

interface Exports {
  memory: WebAssembly.Memory;
  init(width: number, height: number, pixelM: number): number;
  layer_buffer(index: number): number;
  dates_buffer(which: number, count: number): number;
  dates_accepted(): number;
  series_buffer(x: number, y: number, across: number, down: number): number;
  series_read(): void;
  render(mode: number): number;
  range_mm(): number;
  margin_mm(): number;
  value(index: number, x: number, y: number): number;
}

const send = (message: Response, transfer: Transferable[] = []) => postMessage(message, { transfer });

let wasm: Exports;
let manifest: Manifest;
let scene: URL;
const tiles = new Map<string, DataView>();

async function get(url: URL): Promise<globalThis.Response> {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${response.status} ${url.pathname}`);
  return response;
}

/** Downloads a gzipped file and checks its size. */
async function bytes(url: URL, expected: number): Promise<ArrayBuffer> {
  let data = await (await get(url)).arrayBuffer();
  // Some servers already inflate .gz files; check the gzip magic number.
  const head = new Uint8Array(data, 0, 2);
  if (head[0] === 0x1f && head[1] === 0x8b) {
    const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream("gzip"));
    data = await new globalThis.Response(stream).arrayBuffer();
  }
  if (data.byteLength !== expected) throw new Error(`${url.pathname}: wrong size`);
  return data;
}

/** Where a tile of the series lies, how big it is and its bytes. */
async function tileOf(tx: number, ty: number) {
  const { series, days, width, height } = manifest;
  const [x, y] = [tx * series!.tile, ty * series!.tile];
  const across = Math.min(series!.tile, width - x);
  const down = Math.min(series!.tile, height - y);
  const url = new URL(`series/${tx}_${ty}.i16.gz`, scene);
  return { x, y, across, down, url, fetch: () => bytes(url, across * down * days!.length * 2) };
}

/**
 * Tells the engine on which dates each point was measured, so that it paints a
 * rate only where the sentence of the point would say one. The tiles are not
 * kept here: a reading keeps the ones it asks for.
 */
async function measuredDates(): Promise<void> {
  const { series, width, height } = manifest;
  if (!series) return;
  const places = [];
  for (let ty = 0; ty * series.tile < height; ty++) for (let tx = 0; tx * series.tile < width; tx++) places.push([tx, ty] as const);
  await Promise.all(
    places.map(async ([tx, ty]) => {
      const tile = await tileOf(tx, ty);
      const data = await tile.fetch();
      // Pointer first: allocating can replace memory.buffer.
      const pointer = wasm.series_buffer(tile.x, tile.y, tile.across, tile.down);
      if (!pointer) throw new Error("bad series tile");
      new Uint8Array(wasm.memory.buffer, pointer, data.byteLength).set(new Uint8Array(data));
      wasm.series_read();
    }),
  );
}

/** The history of one pixel, fetching only the tile that holds it. */
async function history(x: number, y: number): Promise<number[] | undefined> {
  const { series, days } = manifest;
  if (!series || !days) return undefined;
  const found = await tileOf(Math.floor(x / series.tile), Math.floor(y / series.tile));
  const { across, down, url } = found;
  let tile = tiles.get(url.href);
  if (!tile) {
    tile = new DataView(await found.fetch());
    tiles.set(url.href, tile);
  }
  const at = (y - found.y) * across + (x - found.x);
  return days.map((_, date) => {
    const raw = tile.getInt16((date * across * down + at) * 2, true);
    return raw === -32768 ? Number.NaN : raw * series.scale;
  });
}

async function load(url: string): Promise<boolean> {
  const base = (scene = new URL(url));
  const module = await (await get(new URL("../../suelovivo.wasm", base))).arrayBuffer();
  wasm = (await WebAssembly.instantiate(module)).instance.exports as unknown as Exports;
  manifest = (await (await get(base)).json()) as Manifest;
  const reason = refusal(manifest);
  if (reason) {
    send({ type: "refused", message: reason });
    return false;
  }
  if (!wasm.init(manifest.width, manifest.height, manifest.pixel_m)) throw new Error("bad scene size");
  if (manifest.days && manifest.sigma_date) {
    for (const [which, values] of [manifest.days, manifest.sigma_date].entries()) {
      const pointer = wasm.dates_buffer(which, values.length);
      if (!pointer) throw new Error("too many dates");
      new Float64Array(wasm.memory.buffer, pointer, values.length).set(values);
    }
    if (!wasm.dates_accepted()) throw new Error("dates refused");
  }
  await Promise.all(
    LAYERS.map(async (name, index) => {
      const layer = manifest.layers[name];
      if (!layer) return;
      const expected = manifest.width * manifest.height * (layer.dtype === "u8" ? 1 : 2);
      const data = await bytes(new URL(`${layer.file}.gz`, base), expected);
      // Ask for the pointer first: allocating can replace memory.buffer.
      const pointer = wasm.layer_buffer(index);
      new Uint8Array(wasm.memory.buffer, pointer, expected).set(new Uint8Array(data));
    }),
  );
  await measuredDates();
  send({ type: "scene", manifest, rangeMm: wasm.range_mm(), marginMm: wasm.margin_mm() });
  return true;
}

function draw(mode: Mode | "relief"): void {
  const pointer = wasm.render({ rings: 0, mm: 1, relief: 2 }[mode]);
  const length = manifest.width * manifest.height * 4;
  const rgba = wasm.memory.buffer.slice(pointer, pointer + length);
  send({ type: mode === "relief" ? "relief" : "pixels", width: manifest.width, height: manifest.height, rgba }, [rgba]);
}

async function handle(request: Request): Promise<void> {
  if (request.type === "load") {
    if (await load(request.url)) {
      draw("relief");
      draw(request.mode);
    }
  } else if (request.type === "mode") {
    draw(request.mode);
  } else {
    const at = (index: number) => wasm.value(index, request.x, request.y);
    send({
      type: "reading",
      x: request.x,
      y: request.y,
      reading: {
        los: at(1),
        sigma: at(2),
        coherence: at(3),
        height: at(4),
        velocity: at(5),
        ci95: at(6),
        series: await history(request.x, request.y),
      },
    });
  }
}

// One at a time, so a scene being replaced never answers for the new one.
let queue = Promise.resolve();
addEventListener("message", (event: MessageEvent<Request>) => {
  queue = queue
    .then(() => handle(event.data))
    .catch((error: unknown) => send({ type: "error", message: String(error) }));
});
