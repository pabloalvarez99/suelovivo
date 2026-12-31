/**
 * One scene of the viewer. Each load makes its own: its own engine, manifest and
 * tiles, asked for once. The map, the sentence and the curve all read from it,
 * and nothing that arrives for one scene can reach another.
 */
import { refusal, whole } from "./gate.ts";
import { LAYERS, type Manifest, type Mode, type Reading } from "./scene.ts";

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

export interface Picture {
  width: number;
  height: number;
  rgba: ArrayBuffer;
}

/** A scene that is complete. */
export interface Scene {
  manifest: Manifest;
  rangeMm: number;
  marginMm: number;
  draw(mode: Mode | "relief"): Picture;
  read(x: number, y: number): Reading;
}

/** Tiles on their way at once: as many as a browser sends one server over HTTP/1.1. */
export const TILES_AT_ONCE = 6;

/** A tile of the series: where it lies, how big it is and its bytes. */
interface Tile {
  x: number;
  y: number;
  across: number;
  down: number;
  data: DataView;
}

async function get(url: URL, signal: AbortSignal): Promise<Response> {
  const response = await fetch(url, { signal });
  if (!response.ok) throw new Error(`${response.status} ${url.pathname}`);
  return response;
}

/** Downloads a gzipped file and checks its size. */
async function bytes(url: URL, expected: number, signal: AbortSignal): Promise<ArrayBuffer> {
  let data = await (await get(url, signal)).arrayBuffer();
  // Some servers already inflate .gz files; check the gzip magic number.
  const head = new Uint8Array(data).subarray(0, 2);
  if (head[0] === 0x1f && head[1] === 0x8b) {
    const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream("gzip"));
    data = await new Response(stream).arrayBuffer();
  }
  if (data.byteLength !== expected) throw new Error(`${url.pathname}: wrong size`);
  return data;
}

/**
 * Downloads every tile of the series, a few at a time, and tells the engine on
 * which dates each point was measured, so that it paints a rate only where the
 * sentence of the point would say one.
 */
async function tilesOf(wasm: Exports, manifest: Manifest, base: URL, signal: AbortSignal): Promise<Tile[]> {
  const { series, days, width, height } = manifest;
  if (!series || !days) return [];
  const columns = Math.ceil(width / series.tile);
  const tiles = new Array<Tile>(columns * Math.ceil(height / series.tile));
  let next = 0;
  async function fetchSome(): Promise<void> {
    while (next < tiles.length && !signal.aborted) {
      const index = next++;
      const [tx, ty] = [index % columns, Math.floor(index / columns)];
      const [x, y] = [tx * series!.tile, ty * series!.tile];
      const across = Math.min(series!.tile, width - x);
      const down = Math.min(series!.tile, height - y);
      const url = new URL(`series/${tx}_${ty}.i16.gz`, base);
      const data = await bytes(url, across * down * days!.length * 2, signal);
      // Pointer first: allocating can replace memory.buffer.
      const pointer = wasm.series_buffer(x, y, across, down);
      if (!pointer) throw new Error("bad series tile");
      new Uint8Array(wasm.memory.buffer, pointer, data.byteLength).set(new Uint8Array(data));
      wasm.series_read();
      tiles[index] = { x, y, across, down, data: new DataView(data) };
    }
  }
  await Promise.all(Array.from({ length: TILES_AT_ONCE }, fetchSome));
  return tiles;
}

/** The history of one pixel, mm per date. */
function history({ series, days, width }: Manifest, tiles: Tile[], x: number, y: number): number[] | undefined {
  if (!series || !days) return undefined;
  const tile = tiles[Math.floor(y / series.tile) * Math.ceil(width / series.tile) + Math.floor(x / series.tile)]!;
  const at = (y - tile.y) * tile.across + (x - tile.x);
  return days.map((_, date) => {
    const raw = tile.data.getInt16((date * tile.across * tile.down + at) * 2, true);
    return raw === -32768 ? Number.NaN : raw * series.scale;
  });
}

/**
 * The scene at `url`, whole, or why it is refused. Throws if any part of it
 * fails or `signal` aborts.
 */
export async function openScene(url: string, signal: AbortSignal): Promise<Scene | { refused: string }> {
  const base = new URL(url);
  const module = await (await get(new URL("../../suelovivo.wasm", base), signal)).arrayBuffer();
  const wasm = (await WebAssembly.instantiate(module)).instance.exports as unknown as Exports;
  const manifest = (await (await get(base, signal)).json()) as Manifest;
  const refused = refusal(manifest);
  if (refused) return { refused };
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
      const data = await bytes(new URL(`${layer.file}.gz`, base), expected, signal);
      // Ask for the pointer first: allocating can replace memory.buffer.
      const pointer = wasm.layer_buffer(index);
      new Uint8Array(wasm.memory.buffer, pointer, expected).set(new Uint8Array(data));
    }),
  );
  const tiles = await tilesOf(wasm, manifest, base, signal);
  signal.throwIfAborted();
  return {
    manifest,
    rangeMm: wasm.range_mm(),
    marginMm: wasm.margin_mm(),
    draw(mode) {
      const pointer = wasm.render({ rings: 0, mm: 1, relief: 2 }[mode]);
      const length = manifest.width * manifest.height * 4;
      return { width: manifest.width, height: manifest.height, rgba: wasm.memory.buffer.slice(pointer, pointer + length) as ArrayBuffer };
    },
    read(x, y) {
      if (!whole(x, 0, manifest.width - 1) || !whole(y, 0, manifest.height - 1)) throw new Error("point outside the map");
      const at = (index: number) => wasm.value(index, x, y);
      return {
        los: at(1),
        sigma: at(2),
        coherence: at(3),
        height: at(4),
        velocity: at(5),
        ci95: at(6),
        series: history(manifest, tiles, x, y),
      };
    },
  };
}
