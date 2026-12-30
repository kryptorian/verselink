// Hologram head for the copilot: a realistic human head drawn as thousands of glowing points,
// with voice bars either side. The head shape comes from the "Infinite, 3D Head Scan" by
// Lee Perry-Smith (CC BY 3.0, see vendor/head-LICENSE.txt), turned into points by
// tools/make_head_points.py. Drawn with three.js (MIT, bundled in vendor/).
// The jaw opens and the bars move while the copilot speaks, following the words being said
// (timed from the text, not from the sound). It only draws while shown, at most 30 frames a second.
import * as T from "./vendor/three.min.js";

const POINTS_URL = new URL("./vendor/head-points.bin", import.meta.url);
const HINGE = [-0.043, 0.075]; // jaw hinge (y, z) in head units, from make_head_points.py
let pointsData = null; // shared between heads on one page

const VERT = `
attribute vec3 nrm; attribute float detail; attribute float jaw; attribute float lip; attribute float rnd;
uniform float uTime; uniform float uOpen; uniform float uSize; uniform vec2 uHinge;
varying float vB; varying float vSpark;
void main() {
  vec3 p = position; vec3 n = nrm;
  float a = uOpen * jaw;
  if (a > 0.0) {
    float c = cos(a), s = sin(a);
    vec2 q = p.yz - uHinge;
    p.yz = uHinge + vec2(q.x * c - q.y * s, q.x * s + q.y * c);
    n.yz = vec2(n.y * c - n.z * s, n.y * s + n.z * c);
  }
  vec4 mv = modelViewMatrix * vec4(p, 1.0);
  vec3 vn = normalize(normalMatrix * n);
  float facing = vn.z;                       // towards the camera
  float rim = 1.0 - abs(facing);
  float back = facing < 0.0 ? 0.12 : 1.0;    // far side shows faintly through
  float lam = max(dot(vn, normalize(vec3(-0.35, 0.45, 0.82))), 0.0);
  float scan = smoothstep(0.06, 0.0, abs(p.y - (1.2 - mod(uTime * 0.45, 2.8))));
  vSpark = rnd > 0.85 ? pow(0.5 + 0.5 * sin(uTime * (1.5 + rnd * 2.5) + rnd * 60.0), 40.0) : 0.0;
  float dt = pow(detail, 0.7);
  vB = back * (0.04 + 0.6 * lam * lam + 1.3 * dt + 0.5 * rim * rim + 0.6 * scan) + vSpark * 0.8;
  // Lips are outlined, brighter as the mouth opens.
  vB += back * lip * (0.5 + 5.0 * uOpen);
  gl_PointSize = uSize * (0.6 + 1.0 * dt + 0.6 * lip + 1.0 * vSpark) / -mv.z;
  gl_Position = projectionMatrix * mv;
}`;
const FRAG = `
uniform vec3 uColor; varying float vB; varying float vSpark;
void main() {
  float d = length(gl_PointCoord - 0.5);
  if (d > 0.5) discard;
  float a = smoothstep(0.5, 0.1, d);
  vec3 col = mix(uColor, vec3(0.85, 1.0, 1.0), clamp(vSpark * 0.7, 0.0, 1.0));
  gl_FragColor = vec4(col * vB * a, a);
}`;

// How far the mouth opens for a letter (rough, by sound shape).
function openness(ch) {
  const c = ch.toLowerCase();
  if ("aáàâä".includes(c)) return 1;
  if ("oóòöu".includes(c)) return 0.75;
  if ("eéèiíy".includes(c)) return 0.55;
  if ("mbp".includes(c)) return 0.02;
  if ("fvw".includes(c)) return 0.2;
  if (/[a-z]/.test(c)) return 0.35;
  return 0.04; // spaces and punctuation: nearly closed
}

async function loadPoints() {
  if (!pointsData) pointsData = fetch(POINTS_URL).then((r) => { if (!r.ok) throw new Error(`head points ${r.status}`); return r.arrayBuffer(); });
  return pointsData;
}

export class HoloHead {
  constructor(container, { size = 150, color = "#3fe0ff", bars = true } = {}) {
    this.h = size;
    this.w = bars ? Math.round(size * 1.9) : size;
    this.color = color;
    this.running = false;
    this.last = 0;
    this.t0 = performance.now();
    this.open = 0;
    this.level = 0;
    this.speech = null;
    this.loop = this.loop.bind(this);

    const box = document.createElement("div");
    box.className = "holohead";
    box.style.cssText = `position:relative;width:${this.w}px;height:${this.h}px`;
    container.appendChild(box);
    this.box = box;
    const dpr = Math.min(2, devicePixelRatio || 1);
    if (bars) {
      this.bars = document.createElement("canvas");
      this.bars.width = this.w * dpr; this.bars.height = this.h * dpr;
      this.bars.style.cssText = "position:absolute;inset:0;width:100%;height:100%";
      box.appendChild(this.bars);
      this.bctx = this.bars.getContext("2d");
      this.bctx.scale(dpr, dpr);
      const n = Math.max(10, Math.round((this.w - this.h * 0.55) / 2 / 6));
      this.barState = Array.from({ length: n * 2 }, (_, i) => ({ v: 0, seed: Math.random() * 100, side: i < n ? -1 : 1, k: (i % n) / n }));
    }

    this.renderer = new T.WebGLRenderer({ alpha: true, antialias: false, premultipliedAlpha: true });
    this.renderer.setPixelRatio(dpr);
    this.renderer.setSize(this.w, this.h);
    this.renderer.setClearColor(0x000000, 0);
    // With its size: without it the browser shows the canvas at its pixel size, twice too big on a
    // screen scaled to 200%.
    this.renderer.domElement.style.cssText = "position:absolute;inset:0;width:100%;height:100%";
    box.appendChild(this.renderer.domElement);
    this.dpr = dpr;

    this.scene = new T.Scene();
    this.camera = new T.PerspectiveCamera(30, this.w / this.h, 0.1, 50);
    this.camera.position.set(0, -0.02, 4.25);
    this.head = new T.Group();
    this.scene.add(this.head);
    this.mat = new T.ShaderMaterial({
      vertexShader: VERT, fragmentShader: FRAG, transparent: true, depthWrite: false, blending: T.AdditiveBlending,
      uniforms: { uTime: { value: 0 }, uOpen: { value: 0 }, uSize: { value: 0 }, uHinge: { value: [...HINGE] }, uColor: { value: new T.Color(color) } },
    });
    this.resizePoints();
    this.ready = loadPoints().then((buf) => this.build(buf)).catch((e) => console.warn("hologram head:", e));
  }

  resizePoints() {
    // Point size in pixels at distance 1; scaled with the canvas so small heads stay dense.
    this.mat.uniforms.uSize.value = 0.0062 * this.h * this.dpr * 4.6;
  }

  build(buf) {
    const a = new Int16Array(buf);
    const n = a.length / 9;
    const pos = new Float32Array(n * 3), nrm = new Float32Array(n * 3), det = new Float32Array(n), jaw = new Float32Array(n), lip = new Float32Array(n), rnd = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      const o = i * 9;
      for (let k = 0; k < 3; k++) { pos[i * 3 + k] = a[o + k] / 16000; nrm[i * 3 + k] = a[o + 3 + k] / 32767; }
      det[i] = a[o + 6] / 32767;
      jaw[i] = a[o + 7] / 32767;
      lip[i] = a[o + 8] / 32767;
      rnd[i] = Math.random();
    }
    const g = new T.BufferGeometry();
    g.setAttribute("position", new T.BufferAttribute(pos, 3));
    g.setAttribute("nrm", new T.BufferAttribute(nrm, 3));
    g.setAttribute("detail", new T.BufferAttribute(det, 1));
    g.setAttribute("jaw", new T.BufferAttribute(jaw, 1));
    g.setAttribute("lip", new T.BufferAttribute(lip, 1));
    g.setAttribute("rnd", new T.BufferAttribute(rnd, 1));
    this.points = new T.Points(g, this.mat);
    this.head.add(this.points);
  }

  setColor(color) {
    this.color = color;
    this.mat.uniforms.uColor.value.set(color);
  }

  /** Mouth and bars move through `text` over `ms` milliseconds. */
  speak(text, ms) {
    this.speech = { text: String(text || ""), start: performance.now(), ms: Math.max(400, ms) };
    this.start();
  }

  /** Mouth and bars follow the real sound: loudness 0..1 every `step` ms, for `ms` milliseconds. */
  speakLevels(levels, step, ms) {
    this.speech = { levels, step, start: performance.now(), ms: Math.max(200, ms) };
    this.start();
  }

  start() {
    if (this.running) return;
    this.running = true;
    requestAnimationFrame(this.loop);
  }

  stop() { this.running = false; }

  drawBars(t) {
    const ctx = this.bctx, w = this.w, h = this.h, mid = h / 2;
    ctx.clearRect(0, 0, w, h);
    const inner = this.h * 0.34; // gap kept clear around the face
    const reach = w / 2 - inner;
    const c = new T.Color(this.color);
    const rgb = `${Math.round(c.r * 255)},${Math.round(c.g * 255)},${Math.round(c.b * 255)}`;
    for (const b of this.barState) {
      // Taller near the head while speaking, a quiet shimmer otherwise.
      const wave = 0.5 + 0.5 * Math.sin(t * 7 + b.seed + b.k * 9);
      const noise = 0.5 + 0.5 * Math.sin(t * 13.3 + b.seed * 3.1);
      const target = 0.06 + 0.04 * noise + this.level * (0.25 + 0.75 * wave * noise) * (1 - b.k * 0.55);
      b.v += (target - b.v) * 0.35;
      const x = w / 2 + b.side * (inner + b.k * reach);
      const len = Math.min(h * 0.46, b.v * h * 0.62);
      const fade = (1 - b.k) * 0.85 + 0.15;
      ctx.fillStyle = `rgba(${rgb},${0.35 * fade})`;
      ctx.fillRect(x - 0.5, mid - len, 1, len * 2);
      const core = len * (0.35 + 0.3 * noise);
      ctx.fillStyle = `rgba(${rgb},${0.9 * fade})`;
      ctx.fillRect(x - 1.5, mid - core * (0.4 + 0.6 * wave), 3, core * 1.4);
      if (noise > 0.9) { ctx.fillStyle = `rgba(220,255,255,${0.8 * fade})`; ctx.fillRect(x - 1.5, mid - len - 3, 3, 3); }
    }
  }

  loop(now) {
    if (!this.running) return;
    requestAnimationFrame(this.loop);
    if (now - this.last < 33) return; // 30 frames a second is plenty
    this.last = now;
    const t = (now - this.t0) / 1000;
    this.mat.uniforms.uTime.value = t;
    // Idle drift.
    this.head.rotation.y = Math.sin(t * 0.45) * 0.2;
    this.head.rotation.x = Math.sin(t * 0.33) * 0.05 + 0.04;
    this.head.position.y = Math.sin(t * 1.1) * 0.02;
    // Jaw follows the letters being spoken.
    let target = 0;
    const s = this.speech;
    if (s) {
      const k = (now - s.start) / s.ms;
      if (k >= 1) this.speech = null;
      else if (s.levels) {
        const lv = s.levels[Math.floor((now - s.start) / s.step)] ?? 0;
        target = Math.min(1, Math.max(0, (lv - 0.08) * 1.25));
      } else if (s.text.length) {
        const pos = k * s.text.length;
        const ch = s.text[Math.floor(pos)] ?? " ";
        const wobble = 0.75 + 0.25 * Math.sin(pos * Math.PI); // open-close within each letter
        target = openness(ch) * wobble;
      }
    }
    this.open += (target - this.open) * 0.45;
    this.level += ((s ? 0.35 + 0.65 * this.open : 0) - this.level) * 0.25;
    this.mat.uniforms.uOpen.value = this.open * 0.42;
    if (this.bars) this.drawBars(t);
    this.renderer.render(this.scene, this.camera);
  }
}
