// Size against time and memory for the viewer's renderer: `npm run bench`.
import { readFileSync } from "node:fs";
import { cpus } from "node:os";

const bytes = readFileSync(new URL("../public/suelovivo.wasm", import.meta.url));
console.log(`# ${cpus()[0].model}, node ${process.version}, one thread`);
console.log("side\tpixels\trender_ms\twasm_MiB");
for (const side of [256, 512, 1024, 2048, 4096]) {
  const { instance } = await WebAssembly.instantiate(bytes);
  const wasm = instance.exports;
  wasm.init(side, side, 100);
  // phase, los, sigma, coherence, height; fixed contents, all pixels coherent.
  for (const [index, width] of [2, 2, 2, 1, 2].entries()) {
    const pointer = wasm.layer_buffer(index);
    const buffer = new Uint8Array(wasm.memory.buffer, pointer, side * side * width);
    for (let i = 0; i < buffer.length; i++) buffer[i] = index === 3 ? 200 : (i * 7) % 251;
  }
  const times = [];
  for (let run = 0; run < 5; run++) {
    const start = performance.now();
    wasm.render(1);
    times.push(performance.now() - start);
  }
  times.sort((a, b) => a - b);
  const mib = wasm.memory.buffer.byteLength / 1048576;
  console.log(`${side}\t${side * side}\t${times[2].toFixed(1)}\t${mib.toFixed(0)}`);
}
