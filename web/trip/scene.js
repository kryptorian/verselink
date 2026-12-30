// A small 3D view: meshes drawn by the graphics card (WebGL), turned with the mouse. The terrain
// (terrain.js) and the caves (cavern.js) bring their own meshes and colours.

/** 4x4 matrices by columns. */
const mul = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k]; return o; };
const PITCH = [0.12, 1.5];

/**
 * `vert`, `frag`: the shaders; `each`: numbers per point of a mesh, { name: count } in the order they
 * stand in its data. In the shaders: `view` (the matrix), `eye` and every number given to draw().
 * `onMove()`: the camera moved, draw again. Null: no graphics card for it.
 */
export function makeScene(host, { vert, frag, each, onMove, near = 0.5, farthest = 9 }) {
  const canvas = document.createElement("canvas"), g = canvas.getContext("webgl2", { alpha: true, antialias: true, premultipliedAlpha: true });
  if (!g) return null;
  canvas.className = "sc3-canvas";
  host.prepend(canvas);
  const prog = g.createProgram();
  for (const [type, text] of [[g.VERTEX_SHADER, vert], [g.FRAGMENT_SHADER, frag]]) { const s = g.createShader(type); g.shaderSource(s, `#version 300 es\nprecision highp float;\n${text}`); g.compileShader(s); if (!g.getShaderParameter(s, g.COMPILE_STATUS)) console.warn("3D view:", g.getShaderInfoLog(s)); g.attachShader(prog, s); }
  g.linkProgram(prog);
  if (!g.getProgramParameter(prog, g.LINK_STATUS)) { canvas.remove(); return null; }
  const at = (n) => g.getUniformLocation(prog, n), uni = new Map();
  const wide = Object.values(each).reduce((a, b) => a + b, 0);
  let meshes = [], W = 0, H = 0, cam = { yaw: 0.7, pitch: 0.62, far: 3.1, x: 0, y: 0, z: 0 }, m = null, eye = [0, 0, 0], start = { ...cam };

  function look() {
    const cp = Math.cos(cam.pitch), sp = Math.sin(cam.pitch), cy = Math.cos(cam.yaw), sy = Math.sin(cam.yaw);
    eye = [cam.x + cam.far * cp * sy, cam.y + cam.far * sp, cam.z + cam.far * cp * cy];
    const right = [cy, 0, -sy], back = [cp * sy, sp, cp * cy], up = [-sp * sy, cp, -sp * cy], dot = (v) => v[0] * eye[0] + v[1] * eye[1] + v[2] * eye[2];
    const v = new Float32Array([right[0], up[0], back[0], 0, right[1], up[1], back[1], 0, right[2], up[2], back[2], 0, -dot(right), -dot(up), -dot(back), 1]);
    const f = 2.1, n = cam.far * 0.02, z = cam.far + 12, p = new Float32Array([f * Math.min(1, H / W), 0, 0, 0, 0, f * Math.min(1, W / H), 0, 0, 0, 0, (z + n) / (n - z), -1, 0, 0, (2 * z * n) / (n - z), 0]);
    m = mul(p, v);
  }
  const api = {
    canvas, cam,
    /** [{ data: Float32Array, index: Uint32Array, set: { name: number } }] in drawing order. */
    set(list) {
      for (const o of meshes) { g.deleteVertexArray(o.vao); g.deleteBuffer(o.vb); g.deleteBuffer(o.ib); }
      meshes = list.map((l) => {
        const vao = g.createVertexArray(), vb = g.createBuffer(), ib = g.createBuffer();
        g.bindVertexArray(vao);
        g.bindBuffer(g.ARRAY_BUFFER, vb); g.bufferData(g.ARRAY_BUFFER, l.data, g.STATIC_DRAW);
        let off = 0;
        for (const [name, n] of Object.entries(each)) { const a = g.getAttribLocation(prog, name); if (a >= 0) { g.enableVertexAttribArray(a); g.vertexAttribPointer(a, n, g.FLOAT, false, wide * 4, off * 4); } off += n; }
        g.bindBuffer(g.ELEMENT_ARRAY_BUFFER, ib); g.bufferData(g.ELEMENT_ARRAY_BUFFER, l.index, g.STATIC_DRAW);
        return { vao, vb, ib, n: l.index.length, set: l.set ?? {}, inside: l.inside };
      });
    },
    draw(set = {}) {
      const b = host.getBoundingClientRect(), d = Math.min(1.5, devicePixelRatio || 1);
      if (!b.width) return;
      [W, H] = [b.width, b.height];
      const w = Math.round(W * d), h = Math.round(H * d);
      if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
      look();
      g.viewport(0, 0, w, h); g.clearColor(0, 0, 0, 0); g.clear(g.COLOR_BUFFER_BIT | g.DEPTH_BUFFER_BIT);
      g.enable(g.DEPTH_TEST); g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA);
      g.useProgram(prog);
      const put = (k, v) => { if (!uni.has(k)) uni.set(k, at(k)); const l = uni.get(k); if (l) { if (Array.isArray(v)) g[`uniform${v.length}f`](l, ...v); else g.uniform1f(l, v); } };
      g.uniformMatrix4fv(at("view"), false, m); put("eye", eye);
      for (const o of meshes) {
        for (const [k, v] of Object.entries({ ...set, ...o.set })) put(k, v);
        // Seen from outside, only the far side of a tunnel shows: you look into it.
        if (o.inside) { g.enable(g.CULL_FACE); g.cullFace(g.FRONT); } else g.disable(g.CULL_FACE);
        g.bindVertexArray(o.vao); g.drawElements(g.TRIANGLES, o.n, g.UNSIGNED_INT, 0);
      }
    },
    /** Where a place stands on the picture, and how far from the eye. */
    project(x, y, z) {
      const w = m[3] * x + m[7] * y + m[11] * z + m[15];
      return { x: ((m[0] * x + m[4] * y + m[8] * z + m[12]) / w * 0.5 + 0.5) * W, y: (0.5 - (m[1] * x + m[5] * y + m[9] * z + m[13]) / w * 0.5) * H, far: w, front: w > 0 };
    },
    size: () => ({ W, H }),
    look(c) { Object.assign(cam, c); start = { ...cam }; },
    home() { Object.assign(cam, start); onMove(); },
    zoom(times) { cam.far = Math.max(near, Math.min(farthest, cam.far * times)); onMove(); },
    end() { canvas.remove(); g.getExtension("WEBGL_lose_context")?.loseContext(); },
  };

  // Drag turns it, the right button or Shift moves it, two fingers zoom.
  const held = new Map();
  let wait = 0;
  const later = () => { wait ||= requestAnimationFrame(() => { wait = 0; onMove(); }); };
  host.addEventListener("contextmenu", (e) => e.preventDefault());
  host.addEventListener("pointerdown", (e) => { if (e.target.closest("button, select, label")) return; held.set(e.pointerId, { x: e.clientX, y: e.clientY }); host.setPointerCapture(e.pointerId); });
  host.addEventListener("pointermove", (e) => {
    const p = held.get(e.pointerId);
    if (!p) return;
    const dx = e.clientX - p.x, dy = e.clientY - p.y, gap = () => { const [a, b] = [...held.values()]; return Math.hypot(a.x - b.x, a.y - b.y) || 1; }, was = held.size === 2 ? gap() : 0;
    [p.x, p.y] = [e.clientX, e.clientY];
    if (was) cam.far = Math.max(near, Math.min(farthest, cam.far * was / gap()));
    else if (e.buttons & 2 || e.shiftKey) {
      const k = cam.far / 2.1 / Math.min(W, H) * 2, cy = Math.cos(cam.yaw), sy = Math.sin(cam.yaw), up = dy / Math.max(0.35, Math.sin(cam.pitch));
      cam.x = Math.max(-1.5, Math.min(1.5, cam.x - (dx * cy + up * sy) * k)); cam.z = Math.max(-1.5, Math.min(1.5, cam.z + (dx * sy - up * cy) * k));
    } else { cam.yaw -= dx * 0.008; cam.pitch = Math.max(PITCH[0], Math.min(PITCH[1], cam.pitch + dy * 0.006)); }
    later();
  });
  for (const t of ["pointerup", "pointercancel"]) host.addEventListener(t, (e) => held.delete(e.pointerId));
  return api;
}
