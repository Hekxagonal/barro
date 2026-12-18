// Draws a model from the program of its distance field, on the GPU (WebGPU).
// The frame layout is in crates/barro-viewer/src/frame.rs; the shader that
// runs the program is sdf.wgsl.

const MAGIC = 0x46445342; // "BSDF"
const MODES = { clay: 0, parts: 1, silhouette: 2, curvature: 3 };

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
  const gpu = { device, format, pipeline, lost: false };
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
  context.configure({ device, format, alphaMode: 'premultiplied' });

  const uniforms = new Float32Array(44);
  const uniformBuffer = device.createBuffer({
    size: uniforms.byteLength,
    usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
  });
  let bindGroup = null;
  let buffers = [];

  // A storage buffer cannot be empty: there is always room for one record.
  function storage(numbers) {
    const buffer = device.createBuffer({
      size: Math.max(numbers.byteLength, 64),
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    });
    if (numbers.byteLength) device.queue.writeBuffer(buffer, 0, numbers);
    return buffer;
  }

  return {
    get lost() {
      return gpu.lost;
    },

    // Takes a frame; returns false when it is not one.
    setProgram(buffer) {
      if (!isProgram(buffer)) return false;
      const view = new DataView(buffer);
      const ops = view.getUint32(8, true);
      const records = view.getUint32(12, true);
      const header = new Float32Array(buffer, 16, 12);
      for (const old of buffers) old.destroy();
      buffers = [
        storage(new Float32Array(buffer, 64, ops * 16)),
        storage(new Float32Array(buffer, 64 + ops * 64, records * 12)),
      ];
      bindGroup = device.createBindGroup({
        layout: pipeline.getBindGroupLayout(0),
        entries: [
          { binding: 0, resource: { buffer: uniformBuffer } },
          { binding: 1, resource: { buffer: buffers[0] } },
          { binding: 2, resource: { buffer: buffers[1] } },
        ],
      });
      // Brushes and relief can reach a little outside the box of the shapes.
      const pad = header[7] + 1e-4;
      uniforms.set([header[0] - pad, header[1] - pad, header[2] - pad, header[8]], 32);
      uniforms.set([header[3] + pad, header[4] + pad, header[5] + pad, 1 / header[9]], 36);
      uniforms[23] = ops;
      uniforms[27] = header[6];
      uniforms[31] = header[7];
      return true;
    },

    // Draws what `camera` (a three.js perspective camera) sees, into a canvas
    // of `width` by `height` pixels.
    render(camera, mode, width, height) {
      if (!bindGroup || gpu.lost) return;
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }
      camera.updateMatrixWorld();
      const world = camera.matrixWorld.elements;
      const unproject = camera.matrixWorld.clone().multiply(camera.projectionMatrixInverse);
      uniforms.set(unproject.elements, 0);
      uniforms.set([world[12], world[13], world[14], MODES[mode] ?? 0], 16);
      uniforms.set([world[0], world[1], world[2]], 20);
      uniforms.set([world[4], world[5], world[6]], 24);
      uniforms.set([-world[8], -world[9], -world[10]], 28);
      const pixel = (2 * Math.tan((camera.fov * Math.PI) / 360)) / height;
      uniforms.set([width, height, pixel, 0], 40);
      device.queue.writeBuffer(uniformBuffer, 0, uniforms);

      const encoder = device.createCommandEncoder();
      const pass = encoder.beginRenderPass({
        colorAttachments: [
          {
            view: context.getCurrentTexture().createView(),
            clearValue: { r: 0, g: 0, b: 0, a: 0 },
            loadOp: 'clear',
            storeOp: 'store',
          },
        ],
      });
      pass.setPipeline(pipeline);
      pass.setBindGroup(0, bindGroup);
      pass.draw(3);
      pass.end();
      device.queue.submit([encoder.finish()]);
    },
  };
}
