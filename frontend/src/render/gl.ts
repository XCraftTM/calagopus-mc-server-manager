import { type BlockRenderInput, projectFaces, renderBlock, type TextureSource } from './block.ts';

/*
 * Depth-buffered rendering for models whose parts overlap closely (a player in armor holding items).
 * Sorting whole faces back to front can't order a chestplate's shoulder against the helmet, or a
 * sword crossing the leg, so those flicker between right and wrong as the model turns and swings;
 * a depth buffer decides per pixel, like the game does.
 */

const VERTEX = `
attribute vec3 a_pos;
attribute vec2 a_uv;
attribute vec3 a_color;
varying vec2 v_uv;
varying vec3 v_color;
void main() {
  v_uv = a_uv;
  v_color = a_color;
  gl_Position = vec4(a_pos, 1.0);
}`;

const FRAGMENT = `
precision mediump float;
uniform sampler2D u_tex;
varying vec2 v_uv;
varying vec3 v_color;
void main() {
  vec4 c = texture2D(u_tex, v_uv);
  // cutout, as the game renders entity layers
  if (c.a < 0.1) discard;
  gl_FragColor = vec4(c.rgb * v_color * c.a, c.a);
}`;

interface Renderer {
  canvas: HTMLCanvasElement;
  gl: WebGLRenderingContext;
  program: WebGLProgram;
  buffer: WebGLBuffer;
  textures: WeakMap<TextureSource, WebGLTexture>;
}

let shared: Renderer | null | undefined;

function compile(gl: WebGLRenderingContext, type: number, src: string) {
  const s = gl.createShader(type)!;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? 'shader');
  return s;
}

function renderer(): Renderer | null {
  if (shared !== undefined) return shared;
  try {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl', {
      antialias: true,
      premultipliedAlpha: true,
      preserveDrawingBuffer: true,
      alpha: true,
    });
    if (!gl) return (shared = null);
    const program = gl.createProgram()!;
    gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VERTEX));
    gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FRAGMENT));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return (shared = null);
    shared = { canvas, gl, program, buffer: gl.createBuffer()!, textures: new WeakMap() };
    canvas.addEventListener('webglcontextlost', () => {
      shared = undefined;
    });
    return shared;
  } catch {
    return (shared = null);
  }
}

function texture(r: Renderer, img: TextureSource): WebGLTexture {
  const { gl } = r;
  // canvases marked volatile (the enchantment glint) change every frame
  const volatile = !(img instanceof HTMLImageElement) && img.dataset.volatile !== undefined;
  let tex = r.textures.get(img);
  if (tex && !volatile) return tex;
  if (!tex) {
    tex = gl.createTexture()!;
    r.textures.set(img, tex);
  }
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return tex;
}

/**
 * Renders a model like {@link renderBlock}, but with a depth buffer. The returned canvas is shared
 * and redrawn by the next call, so copy it right away. Falls back to the 2D renderer without WebGL.
 */
export function renderModel(input: BlockRenderInput, size: number, units = 16): HTMLCanvasElement {
  const r = renderer();
  if (!r) return renderBlock(input, size, units);
  try {
    return draw(r, input, size, units);
  } catch {
    // e.g. a texture WebGL may not read
    return renderBlock(input, size, units);
  }
}

function draw(r: Renderer, input: BlockRenderInput, size: number, units: number): HTMLCanvasElement {
  const { gl, canvas, program } = r;
  const faces = projectFaces(input, size, units);

  if (canvas.width !== size || canvas.height !== size) {
    canvas.width = size;
    canvas.height = size;
  }
  gl.viewport(0, 0, size, size);
  gl.clearColor(0, 0, 0, 0);
  gl.clearDepth(1);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.enable(gl.DEPTH_TEST);
  gl.depthFunc(gl.LEQUAL);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  // (called through a property name the hook linter doesn't mistake for a React hook)
  gl['useProgram'](program);

  let zMax = 1;
  for (const f of faces) for (const c of f.corners) zMax = Math.max(zMax, Math.abs(c.z));
  zMax *= 1.01;

  // one draw per texture, triangles in clip space: x, y, z, u, v, r, g, b
  const groups = new Map<TextureSource, number[]>();
  for (const f of faces) {
    const isImage = f.img instanceof HTMLImageElement;
    const w = isImage ? (f.img as HTMLImageElement).naturalWidth : f.img.width;
    const h = isImage ? (f.img as HTMLImageElement).naturalHeight : f.img.height;
    const [sx, sy, sw, sh] = f.crop;
    // a hair inside the crop so nearest sampling never picks a neighbouring texel at the edge
    const e = 0.002;
    const u0 = (sx + e) / w,
      u1 = (sx + sw - e) / w,
      v0 = (sy + e) / h,
      v1 = (sy + sh - e) / h;
    const uvs = [
      [u0, v0],
      [u1, v0],
      [u1, v1],
      [u0, v1],
    ];
    const t = f.tint;
    const col = [
      (t === null ? 1 : ((t >> 16) & 255) / 255) * f.shade,
      (t === null ? 1 : ((t >> 8) & 255) / 255) * f.shade,
      (t === null ? 1 : (t & 255) / 255) * f.shade,
    ];
    let list = groups.get(f.img);
    if (!list) groups.set(f.img, (list = []));
    for (const i of [0, 1, 2, 0, 2, 3]) {
      const c = f.corners[i];
      list.push((c.x / size) * 2 - 1, 1 - (c.y / size) * 2, -c.z / zMax, uvs[i][0], uvs[i][1], col[0], col[1], col[2]);
    }
  }

  gl.bindBuffer(gl.ARRAY_BUFFER, r.buffer);
  const pos = gl.getAttribLocation(program, 'a_pos'),
    uv = gl.getAttribLocation(program, 'a_uv'),
    color = gl.getAttribLocation(program, 'a_color');
  gl.enableVertexAttribArray(pos);
  gl.enableVertexAttribArray(uv);
  gl.enableVertexAttribArray(color);
  gl.uniform1i(gl.getUniformLocation(program, 'u_tex'), 0);
  gl.activeTexture(gl.TEXTURE0);
  for (const [img, data] of groups) {
    gl.bindTexture(gl.TEXTURE_2D, texture(r, img));
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STREAM_DRAW);
    gl.vertexAttribPointer(pos, 3, gl.FLOAT, false, 32, 0);
    gl.vertexAttribPointer(uv, 2, gl.FLOAT, false, 32, 12);
    gl.vertexAttribPointer(color, 3, gl.FLOAT, false, 32, 20);
    gl.drawArrays(gl.TRIANGLES, 0, data.length / 8);
  }
  return canvas;
}
