// Draws a model from the program of its distance field, on the GPU (WebGPU).
// The frame layout is in crates/barro-viewer/src/frame.rs; the shader that
// runs the program is sdf.wgsl.

const MAGIC = 0x46445342; // "BSDF"
// How long a band of a picture should keep the GPU, in milliseconds.
const BAND_MS = 100;
const MODES = { clay: 0, parts: 1, silhouette: 2, curvature: 3 };

// The samples of the meshes that were read, by the id of their grid. A grid
// is the same from one revision to the next, so it is asked for once and
// kept: the frame of a program only names it.
const grids = new Map();
const GRIDS = 8;

function gridOf(id, wanted) {
  let grid = grids.get(id);
  if (grid) grids.delete(id);
  else {
    grid = fetch(`/grid/${id}`).then(async (response) => {
      if (!response.ok) throw new Error(`grid ${id}: ${response.status}`);
      return new Uint32Array(await response.arrayBuffer());
    });
    grid.catch(() => {
      if (grids.get(id) === grid) grids.delete(id);
    });
  }
  // The last one used is the last to go, and never one that is wanted now.
  grids.set(id, grid);
  for (const old of grids.keys()) {
    if (grids.size <= GRIDS) break;
    if (!wanted.includes(old)) grids.delete(old);
  }
  return grid;
}

// The samples of a set of grids on the GPU, by the ids of the grids. The
// canvases of a page share them: twelve shirts on one body are one copy of
// the body, kept while a canvas draws from it.
function holdSamples(gpu, key, parts) {
  gpu.samples ??= new Map();
  let set = gpu.samples.get(key);
  if (!set) {
    const words = parts.reduce((sum, part) => sum + part.length, 0);
    // A storage buffer cannot be empty.
    const buffer = gpu.device.createBuffer({
      size: Math.max(words * 4, 64),
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
    let at = 0;
    for (const part of parts) {
      gpu.device.queue.writeBuffer(buffer, at * 4, part);
      at += part.length;
    }
    set = { buffer, users: 0 };
    gpu.samples.set(key, set);
  }
  set.users++;
  return set.buffer;
}

function dropSamples(gpu, key) {
  const set = gpu.samples.get(key);
  if (!set || --set.users > 0) return;
  set.buffer.destroy();
  gpu.samples.delete(key);
}

export const isProgram = (buffer) => buffer.byteLength >= 64 && new DataView(buffer).getUint32(0, true) === MAGIC;

// What a frame says without a GPU: the revision, whether there is anything
// to draw, and the box of the model.
export function describe(buffer) {
  const view = new DataView(buffer);
  const box = new Float32Array(buffer, 16, 6);
  return {
    revision: view.getUint32(4, true),
    empty: view.getUint32(8, true) === 0,
    min: [box[0], box[1], box[2]],
    max: [box[3], box[4], box[5]],
  };
}

// The device and the compiled shader, which every canvas of a page can share.
// Returns null when this browser or this machine cannot do it.
export async function createGpu() {
  if (!navigator.gpu) return null;
  let device;
  try {
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) return null;
    device = await adapter.requestDevice();
  } catch {
    return null;
  }
  const format = navigator.gpu.getPreferredCanvasFormat();

  const code = await (await fetch('/sdf.wgsl')).text();
  const module = device.createShaderModule({ code });
  const info = await module.getCompilationInfo();
  const errors = info.messages.filter((m) => m.type === 'error');
  if (errors.length) {
    for (const m of errors) console.error(`sdf.wgsl:${m.lineNum}:${m.linePos} ${m.message}`);
    return null;
  }
  let pipeline;
  try {
    pipeline = await device.createRenderPipelineAsync({
      layout: 'auto',
      vertex: { module, entryPoint: 'vs' },
      fragment: { module, entryPoint: 'fs', targets: [{ format }] },
      primitive: { topology: 'triangle-list' },
    });
  } catch (error) {
    console.error(error);
    return null;
  }
  const gpu = { device, format, pipeline, lost: false, queue: Promise.resolve() };
  device.lost.then(() => {
    gpu.lost = true;
  });
  return gpu;
}

// Returns null when this browser or this machine cannot do it; the page then
// keeps showing the mesh. A page with several canvases makes one `createGpu`
// and gives it to each.
export async function createRenderer(canvas, shared) {
  const gpu = shared ?? (await createGpu());
  if (!gpu) return null;
  const { device, format, pipeline } = gpu;
  const context = canvas.getContext('webgpu');
  if (!context) return null;
  context.configure({
    device,
    format,
    alphaMode: 'premultiplied',
    usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_DST,
  });

  const uniforms = new Float32Array(44);
  const uniformBuffer = device.createBuffer({
    size: uniforms.byteLength,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });
  let bindGroup = null;
  let buffers = [];
  let meshes = 0; // 1 when the program has a mesh that was read
  let asked = 0; // the last program given: an older one gives up

  // A storage buffer cannot be empty: there is always room for one record.
  function storage(numbers) {
    const buffer = device.createBuffer({
      size: Math.max(numbers.byteLength, 64),
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
    if (numbers.byteLength) device.queue.writeBuffer(buffer, 0, numbers);
    return buffer;
  }

  // The samples on the GPU, and the grids they are of: a program on the same
  // meshes as the one before uses them as they are.
  let sampled = '';
  let samples = holdSamples(gpu, sampled, []);

  let target = null; // the picture being made, copied to the canvas when whole
  let current = 0; // the last picture asked for: an older one gives up
  let busy = false;

  async function drawBands(turn, values, width, height) {
    if (turn !== current || gpu.lost) return false;
    if (target?.width !== width || target?.height !== height) {
      target?.destroy();
      target = device.createTexture({
        size: [width, height],
        format,
        usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC,
      });
    }
    device.queue.writeBuffer(uniformBuffer, 0, values);
    // Thinner bands than this take as long: the slowest pixel sets the time.
    const least = Math.ceil(height / 16);
    let rows = least;
    for (let y = 0; y < height; ) {
      const band = Math.min(rows, height - y);
      const encoder = device.createCommandEncoder();
      const pass = encoder.beginRenderPass({
        colorAttachments: [
          {
            view: target.createView(),
            clearValue: { r: 0, g: 0, b: 0, a: 0 },
            loadOp: y === 0 ? 'clear' : 'load',
            storeOp: 'store',
          },
        ],
      });
      pass.setPipeline(pipeline);
      pass.setBindGroup(0, bindGroup);
      pass.setScissorRect(0, y, width, band);
      pass.draw(3);
      pass.end();
      const sent = performance.now();
      device.queue.submit([encoder.finish()]);
      await device.queue.onSubmittedWorkDone();
      if (turn !== current || gpu.lost) return false;
      y += band;
      const took = Math.max(performance.now() - sent, 1);
      rows = Math.max(least, Math.round(band * Math.min(4, Math.max(0.25, BAND_MS / took))));
    }
    // Resizing a canvas clears it, so only now that there is something to show.
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const encoder = device.createCommandEncoder();
    encoder.copyTextureToTexture({ texture: target }, { texture: context.getCurrentTexture() }, [width, height]);
    device.queue.submit([encoder.finish()]);
    return true;
  }

  return {
    get lost() {
      return gpu.lost;
    },

    // Takes a frame; returns false when it is not one. A program on a mesh
    // whose samples are not here yet returns a promise instead, of true once
    // they are and it can be drawn, or of false when it was given up.
    setProgram(buffer) {
      if (!isProgram(buffer)) return false;
      const view = new DataView(buffer);
      const ops = view.getUint32(8, true);
      const records = view.getUint32(12, true);
      const header = new Float32Array(buffer, 16, 12);
      // The grids of the meshes that were read: two words of id, the blocks
      // of 512 words its samples take, and a word to spare.
      const table = new Uint32Array(buffer, 64 + ops * 64 + records * 48, header[11] * 4);
      const ids = [];
      for (let i = 0; i < table.length; i += 4) {
        ids.push(table[i + 1].toString(16).padStart(8, '0') + table[i].toString(16).padStart(8, '0'));
      }
      const turn = ++asked;
      current++; // a picture of the old program gives up
      busy = false;
      const set = () => {
        for (const old of buffers) old.destroy();
        buffers = [storage(new Float32Array(buffer, 64, ops * 16)), storage(new Float32Array(buffer, 64 + ops * 64, records * 12))];
        bindGroup = device.createBindGroup({
          layout: pipeline.getBindGroupLayout(0),
          entries: [
            { binding: 0, resource: { buffer: uniformBuffer } },
            { binding: 1, resource: { buffer: buffers[0] } },
            { binding: 2, resource: { buffer: buffers[1] } },
            { binding: 3, resource: { buffer: samples } },
          ],
        });
        // Brushes and relief can reach a little outside the box of the shapes.
        const pad = header[7] + 1e-4;
        uniforms.set([header[0] - pad, header[1] - pad, header[2] - pad, header[8]], 32);
        uniforms.set([header[3] + pad, header[4] + pad, header[5] + pad, 1 / header[9]], 36);
        uniforms[23] = ops;
        uniforms[27] = header[6];
        uniforms[31] = header[7];
        meshes = ids.length > 0 ? 1 : 0;
        return true;
      };
      if (ids.join() === sampled) return set();
      // Nothing can be drawn until the samples are here.
      bindGroup = null;
      return Promise.all(ids.map((id) => gridOf(id, ids)))
        .then((parts) => {
          if (turn !== asked || gpu.lost) return false;
          if (parts.some((part, i) => part.length !== table[i * 4 + 2] * 512)) throw new Error('a grid is not the size its program says');
          const all = holdSamples(gpu, ids.join(), parts);
          dropSamples(gpu, sampled);
          samples = all;
          sampled = ids.join();
          return set();
        })
        .catch((error) => {
          console.error(error);
          return false;
        });
    },

    // Whether a picture is being drawn or waits for its turn.
    get busy() {
      return busy;
    },

    // Gives up the picture being drawn; the canvas keeps the last whole one.
    cancel() {
      current++;
      busy = false;
    },

    // Draws what `camera` (a three.js perspective camera) sees, into a canvas
    // of `width` by `height` pixels. A new call takes the place of the one
    // before. Resolves to true once the picture is on the canvas, to false
    // when it was given up.
    //
    // The picture is made in bands, each sent when the one before is done:
    // a model with many parts can take a second, and one long piece of work
    // would hold the whole screen and pile up behind a moving camera.
    render(camera, mode, width, height) {
      const turn = ++current;
      busy = false;
      if (!bindGroup || gpu.lost) return Promise.resolve(false);
      camera.updateMatrixWorld();
      const world = camera.matrixWorld.elements;
      const unproject = camera.matrixWorld.clone().multiply(camera.projectionMatrixInverse);
      uniforms.set(unproject.elements, 0);
      uniforms.set([world[12], world[13], world[14], MODES[mode] ?? 0], 16);
      uniforms.set([world[0], world[1], world[2]], 20);
      uniforms.set([world[4], world[5], world[6]], 24);
      uniforms.set([-world[8], -world[9], -world[10]], 28);
      const pixel = (2 * Math.tan((camera.fov * Math.PI) / 360)) / height;
      uniforms.set([width, height, pixel, meshes], 40);
      busy = true;
      const values = uniforms.slice();
      // The canvases of a page share the device: one draws at a time.
      const job = gpu.queue.then(() => drawBands(turn, values, width, height));
      const settled = job
        .catch((error) => {
          console.error(error);
          return false;
        })
        .then((done) => {
          if (turn === current) busy = false;
          return done;
        });
      gpu.queue = settled;
      return settled;
    },
  };
}
