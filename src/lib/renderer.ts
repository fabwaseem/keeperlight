// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Draws photos with WebGL: one canvas for the whole stage, one viewport per pane.
// Pixels come from Rust as raw RGB; peaking and clipping are computed in the shader.
import { pixelUrl } from "./ipc";
import type { Zoom } from "./store";

const TILE = 1024;
const GPU_BUDGET = 520 * 1024 * 1024;

interface Tex {
  tex: WebGLTexture;
  w: number;
  h: number;
  bytes: number;
  used: number;
  /** Size of the whole picture at 100%, known once a tile has arrived. */
  full?: [number, number];
}
export interface Pane {
  id: number;
  /** Device pixels from the top left of the canvas. */
  x: number;
  y: number;
  w: number;
  h: number;
  zoom: Zoom;
  /** Best guess of the full size until a tile reports it. */
  guess: [number, number];
}
export interface Look {
  peaking: boolean;
  clipping: boolean;
  stage: [number, number, number];
}
export interface Placement {
  x: number;
  y: number;
  w: number;
  h: number;
  scale: number;
}

/** Where the whole picture lands inside a pane, in device pixels. */
export function place(p: Pick<Pane, "w" | "h" | "zoom">, full: [number, number]): Placement {
  const [fw, fh] = full;
  const fit = Math.min(p.w / fw, p.h / fh, 1);
  const s = p.zoom.scale === null ? fit : p.zoom.scale;
  const w = fw * s;
  const h = fh * s;
  const axis = (pane: number, size: number, c: number) =>
    size <= pane ? (pane - size) / 2 : Math.min(0, Math.max(pane - size, pane / 2 - c * size));
  return {
    x: Math.round(axis(p.w, w, p.zoom.x)),
    y: Math.round(axis(p.h, h, p.zoom.y)),
    w,
    h,
    scale: s,
  };
}

/** Long edge of the copy shown while the sharp one is decoded. */
const QUICK = 1024;
const VERT = `#version 300 es
in vec2 p; uniform vec4 r; uniform vec2 v; out vec2 t;
void main(){ t=p; vec2 q=(r.xy+p*r.zw)/v*2.0-1.0; gl_Position=vec4(q.x,-q.y,0,1); }`;
const FRAG = `#version 300 es
precision highp float; in vec2 t; out vec4 o; uniform sampler2D s; uniform vec2 px; uniform bvec2 f; uniform float k;
float y(vec2 q){ return dot(texture(s,q).rgb,vec3(.2126,.7152,.0722)); }
void main(){
  vec3 c=texture(s,t).rgb;
  if(f.y){
    float hi=max(c.r,max(c.g,c.b)), z=step(4.0,mod(gl_FragCoord.x+gl_FragCoord.y,8.0));
    if(hi>.992) c=mix(vec3(.95,.12,.08),c,z*.5); else if(hi<.008) c=mix(vec3(.1,.35,1.),c,z*.5);
  }
  if(f.x){
    float a=y(t+vec2(px.x,0.))-y(t-vec2(px.x,0.)), b=y(t+vec2(0.,px.y))-y(t-vec2(0.,px.y));
    float e=smoothstep(k,k*1.6,length(vec2(a,b)));
    c=mix(c,vec3(.2,1.,.35),e);
  }
  o=vec4(c,1.);
}`;

export class Renderer {
  private gl: WebGL2RenderingContext;
  private prog!: WebGLProgram;
  private u: Record<string, WebGLUniformLocation | null> = {};
  private cache = new Map<string, Tex>();
  private loading = new Map<string, AbortController>();
  private failed = new Map<string, string>();
  private bytes = 0;
  private tick = 0;
  private raf = 0;
  private panes: Pane[] = [];
  private look: Look = { peaking: false, clipping: false, stage: [0.09, 0.09, 0.09] };
  private gen = 0;
  private edge = 2048;
  /** Called after each draw with panes that show final pixels, a smaller copy, still load, or failed. */
  onState: (s: Map<number, "ready" | "soft" | "loading" | string>) => void = () => {};

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", {
      antialias: false,
      alpha: false,
      powerPreference: "high-performance",
    });
    if (!gl)
      throw new Error("This PC's graphics driver does not support WebGL 2. Update the driver and restart.");
    this.gl = gl;
    this.init();
    canvas.addEventListener("webglcontextlost", (e) => e.preventDefault());
    canvas.addEventListener("webglcontextrestored", () => {
      this.cache.clear();
      this.bytes = 0;
      this.init();
      this.redraw();
    });
  }

  private init() {
    const gl = this.gl;
    const shader = (t: number, src: string) => {
      const s = gl.createShader(t) as WebGLShader;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      return s;
    };
    this.prog = gl.createProgram();
    gl.attachShader(this.prog, shader(gl.VERTEX_SHADER, VERT));
    gl.attachShader(this.prog, shader(gl.FRAGMENT_SHADER, FRAG));
    gl.bindAttribLocation(this.prog, 0, "p");
    gl.linkProgram(this.prog);
    // biome-ignore lint/correctness/useHookAtTopLevel: a WebGL call, not a React hook
    gl.useProgram(this.prog);
    for (const n of ["r", "v", "px", "f", "k"]) this.u[n] = gl.getUniformLocation(this.prog, n);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
  }

  dispose() {
    cancelAnimationFrame(this.raf);
    for (const c of this.loading.values()) c.abort();
    for (const t of this.cache.values()) this.gl.deleteTexture(t.tex);
    this.cache.clear();
  }

  show(gen: number, edge: number, panes: Pane[], look: Look) {
    if (gen !== this.gen) {
      for (const c of this.loading.values()) c.abort();
      for (const t of this.cache.values()) this.gl.deleteTexture(t.tex);
      this.cache.clear();
      this.failed.clear();
      this.bytes = 0;
      this.gen = gen;
    }
    this.edge = edge;
    this.panes = panes;
    this.look = look;
    this.redraw();
  }
  redraw() {
    if (!this.raf) this.raf = requestAnimationFrame(() => this.draw());
  }
  fullOf(p: Pane): [number, number] {
    for (const [k, t] of this.cache) if (t.full && k.startsWith(`t${p.id}/`)) return t.full;
    const f = this.cache.get(this.fitKey(p.id)) ?? this.cache.get(`q${p.id}`) ?? this.cache.get(`s${p.id}`);
    if (!f) return p.guess;
    // Keep the guessed scale but the real shape.
    const long = Math.max(...p.guess);
    const k = Math.max(long / Math.max(f.w, f.h), 1);
    return [Math.round(f.w * k), Math.round(f.h * k)];
  }
  private fitKey = (id: number) => `f${id}/${this.edge}`;

  /** Uploads neighbours ahead of time. Everything not wanted any more is cancelled. */
  want(ids: number[]) {
    const keep = new Set([...ids, ...this.panes.map((p) => p.id)]);
    for (const [k, c] of this.loading) {
      if (!keep.has(Number.parseInt(k.slice(1), 10))) {
        c.abort();
        this.loading.delete(k);
      }
    }
    for (const id of ids) this.load(this.fitKey(id), pixelUrl.fit(this.gen, id, this.edge));
  }

  private load(key: string, url: string) {
    if (this.cache.has(key) || this.loading.has(key) || this.failed.has(key)) return;
    const c = new AbortController();
    this.loading.set(key, c);
    const gen = this.gen;
    const done = () => {
      if (this.loading.get(key) === c) this.loading.delete(key);
    };
    fetch(url, { signal: c.signal })
      .then(async (r) => {
        if (!r.ok) throw new Error((await r.text()) || "This frame could not be shown.");
        if (key[0] === "s") {
          const b = await createImageBitmap(await r.blob());
          if (gen === this.gen) this.upload(key, b.width, b.height, b);
          b.close();
          return;
        }
        const buf = await r.arrayBuffer();
        if (c.signal.aborted || gen !== this.gen) return;
        const [w, h, fw, fh] = new Uint32Array(buf, 0, 4);
        this.upload(key, w, h, new Uint8Array(buf, 16), fw ? [fw, fh] : undefined);
      })
      .catch((e) => {
        if (c.signal.aborted || gen !== this.gen) return;
        this.failed.set(key, e instanceof Error ? e.message : String(e));
      })
      .finally(() => {
        done();
        this.redraw();
      });
  }

  private upload(key: string, w: number, h: number, src: Uint8Array | ImageBitmap, full?: [number, number]) {
    const gl = this.gl;
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    if (src instanceof Uint8Array)
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB8, w, h, 0, gl.RGB, gl.UNSIGNED_BYTE, src);
    else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB8, gl.RGB, gl.UNSIGNED_BYTE, src);
    for (const [k, v] of [
      [gl.TEXTURE_MIN_FILTER, gl.LINEAR],
      [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
      [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    ])
      gl.texParameteri(gl.TEXTURE_2D, k, v);
    const bytes = w * h * 4;
    this.cache.set(key, { tex, w, h, bytes, used: ++this.tick, full });
    this.bytes += bytes;
    if (this.bytes > GPU_BUDGET) {
      const live = new Set(this.panes.map((p) => p.id));
      for (const [k, t] of [...this.cache].sort((a, b) => a[1].used - b[1].used)) {
        if (this.bytes <= GPU_BUDGET) break;
        if (k === key || (live.has(Number.parseInt(k.slice(1), 10)) && k[0] !== "t")) continue;
        gl.deleteTexture(t.tex);
        this.bytes -= t.bytes;
        this.cache.delete(k);
      }
    }
  }

  private quad(t: Tex, x: number, y: number, w: number, h: number, sharpen: number, nearest: boolean) {
    const gl = this.gl;
    t.used = ++this.tick;
    gl.bindTexture(gl.TEXTURE_2D, t.tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, nearest ? gl.NEAREST : gl.LINEAR);
    gl.uniform4f(this.u.r, x, y, w, h);
    gl.uniform2f(this.u.px, 1 / t.w, 1 / t.h);
    gl.uniform1f(this.u.k, sharpen);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  private draw() {
    this.raf = 0;
    const gl = this.gl;
    const { width: W, height: H } = this.canvas;
    const states = new Map<number, "ready" | "soft" | "loading" | string>();
    gl.disable(gl.SCISSOR_TEST);
    gl.viewport(0, 0, W, H);
    gl.clearColor(...this.look.stage, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.uniform2f(this.u.v, W, H);
    gl.uniform2i(this.u.f, Number(this.look.peaking), Number(this.look.clipping));
    gl.enable(gl.SCISSOR_TEST);
    for (const p of this.panes) {
      gl.scissor(p.x, H - p.y - p.h, p.w, p.h);
      const fk = this.fitKey(p.id);
      const fit = this.cache.get(fk);
      const full = this.fullOf(p);
      const at = place(p, full);
      this.load(fk, pixelUrl.fit(this.gen, p.id, this.edge));
      const quick = this.cache.get(`q${p.id}`);
      if (!fit && !this.failed.has(fk)) {
        this.load(`s${p.id}`, pixelUrl.thumb(this.gen, p.id));
        // Asked for last, so Rust decodes it first: many cameras store a mid-size copy that takes 10 ms.
        this.load(`q${p.id}`, pixelUrl.fit(this.gen, p.id, QUICK));
      }
      const under = fit ?? quick ?? this.cache.get(`s${p.id}`);
      if (under) this.quad(under, p.x + at.x, p.y + at.y, at.w, at.h, 0.16, false);
      let state: "ready" | "soft" | "loading" | string = fit
        ? "ready"
        : (this.failed.get(fk) ?? (quick ? "soft" : "loading"));
      // Past the resolution of the fitted copy, real pixels are drawn over it in tiles.
      if (fit && at.w > fit.w * 1.02) {
        const s = at.scale;
        const x0 = Math.max(0, Math.floor(-at.x / s / TILE));
        const y0 = Math.max(0, Math.floor(-at.y / s / TILE));
        const x1 = Math.min(Math.ceil(full[0] / TILE), Math.ceil((p.w - at.x) / s / TILE));
        const y1 = Math.min(Math.ceil(full[1] / TILE), Math.ceil((p.h - at.y) / s / TILE));
        for (let ty = y0; ty < y1; ty++) {
          for (let tx = x0; tx < x1; tx++) {
            const k = `t${p.id}/${tx}/${ty}`;
            const t = this.cache.get(k);
            if (t)
              this.quad(
                t,
                p.x + at.x + tx * TILE * s,
                p.y + at.y + ty * TILE * s,
                t.w * s,
                t.h * s,
                0.13,
                s > 2,
              );
            else if (!this.failed.has(k)) {
              state = "loading";
              this.load(k, pixelUrl.tile(this.gen, p.id, tx, ty));
            }
          }
        }
      }
      states.set(p.id, state);
    }
    this.onState(states);
  }
}
