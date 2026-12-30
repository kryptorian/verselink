// The suited pilot of the Body scan in 3D, drawn on the graphics card (WebGL 2): a hologram that turns, breathes
// and shows heart, lungs, stomach and water inside. The shape is our own, made by tools/make_suit.py (suit.bin).
// It draws only when asked (draw), so whoever uses it decides how often. bodyscan.js does, and its still
// picture (suit-still.webp) is this same drawing, made once by tools/make_suit_still.mjs.
const VERT = `#version 300 es
layout(location=0) in vec3 aP; layout(location=1) in vec3 aN; layout(location=2) in vec3 aM;
uniform vec4 uView; uniform float uAspect, uBreath, uBeat; uniform vec3 uGrow;
out vec3 vN, vP, vV; out vec2 vO; flat out float vM;
void main(){
  vec3 p=aP*2.04796875; p.y+=.93; vec3 n=aN; float m=floor(aM.x*255.+.5);
  if(m<9.5){ float c=exp(-pow((p.y-1.36)/.13,2.))*smoothstep(.24,.15,abs(p.x)); p+=n*c*.007*uBreath; p.y+=.005*uBreath*smoothstep(1.2,1.5,p.y); }
  else if(m<10.5){ vec3 o=vec3(.02,1.35,.035); p=o+(p-o)*(1.+.16*uBeat); }
  else if(m<11.5){ vec3 o=vec3(0.,1.40,0.); p=o+(p-o)*(1.+vec3(.05,.035,.08)*uBreath); }
  float c=cos(uView.x),s=sin(uView.x); mat3 Y=mat3(c,0.,-s, 0.,1.,0., s,0.,c);
  float d=cos(uView.y),e=sin(uView.y); mat3 X=mat3(1.,0.,0., 0.,d,e, 0.,-e,d);
  vec3 q=X*(Y*(p-vec3(0.,.93,0.))); vN=X*(Y*n); vP=p; vO=aM.yz; vM=m;
  float w=1.-q.z/uView.z; vV=vec3(-q.xy/uView.z,1.);
  gl_Position=vec4(q.x*uView.w/uAspect,q.y*uView.w,-q.z*.8,w);
}`;
const FRAG = `#version 300 es
precision highp float;
in vec3 vN, vP, vV; in vec2 vO; flat in float vM;
uniform vec3 uC, uO[4]; uniform float uLevel, uSweep, uPass, uSplit, uBeat; out vec4 o;
float line(float v,float w){ float f=fwidth(v); float d=abs(fract(v-.5)-.5); return 1.-smoothstep(w,w+1.,d/max(f,1e-5)); }
void main(){
  vec3 N=normalize(vN), V=normalize(vV); if(dot(N,V)<0.) N=-N;
  float nv=clamp(dot(N,V),0.,1.), rim=pow(1.-nv,2.4), ao=vO.x, bend=vO.y;
  if(uPass>.5){ int k=int(vM)-10; vec3 c=uO[k]; float a=.10+.90*pow(1.-nv,1.5); float g=k==0?1.+.7*uBeat:1.;
    float d=.35+.65*max(dot(N,normalize(vec3(-.4,.7,.6))),0.);
    o=vec4(c*(a*g+.18*d)+vec3(1.)*pow(max(dot(N,normalize(vec3(-.3,.6,.8))),0.),24.)*.35,min(1.,.30+a*.6)); return; }
  vec3 L=normalize(vec3(-.55,.65,.62)), H=normalize(L+V), K=normalize(vec3(.8,.15,.35));
  float dif=max(dot(N,L),0.), fil=max(dot(N,K),0.), sp=pow(max(dot(N,H),0.),vM==2.?90.:vM==4.?26.:38.);
  float base=vM<.5?.20:vM<1.5?.44:vM<2.5?.12:vM<3.5?1.:.26, t, s=0.;
  float occ=ao*ao*(.35+.65*ao);
  t=base*(.16+.95*dif+.30*fil)*occ+rim*(vM<.5?.55:.80)*(.35+.65*ao);
  // Edges of plates catch the light, grooves stay dark.
  float ridge=smoothstep(.60,.92,bend), dent=smoothstep(.42,.10,bend);
  t+=ridge*(vM<.5?.05:.34)*(.35+.65*dif)*ao; t*=1.-.55*dent;
  s+=sp*(vM==1.?.38:vM==4.?.42:vM<.5?.05:.9)*ao;
  if(vM==2.){ vec3 R=reflect(-V,N); float b=smoothstep(.10,.55,R.y)*smoothstep(.95,.55,R.y); float w=smoothstep(.55,.75,-R.x)*smoothstep(-.2,.3,R.y);
    t=.10+.34*b*(.55+.45*N.x*-1.)+.55*rim+.10*(1.-N.y); s=sp*.8+w*.30; }
  if(vM==3.){ t=1.05; s=.35; }
  // Height lines, as on a scan.
  float hl=line(vP.y*62.,.35); t+=hl*(vM==2.||vM==3.?0.:.085)*(.3+.7*ao);
  float on=smoothstep(uLevel+.004,uLevel-.004,vP.y), cut=exp(-pow((vP.y-uLevel)/.006,2.))*step(uLevel,1.86);
  float near=vP.y-uSweep, band=exp(-pow(near/.012,2.))*1.2+(near<0.?exp(near*7.)*.22:0.);
  // The chest is see-through where the organs are.
  float xr=exp(-pow(length(vec2(vP.x/.145,(vP.y-1.285)/.20)),4.));
  t*=1.-.50*xr; s*=1.-.70*xr; t=1.5*t/(1.+.38*t); s*=1.15; // brighter, without burning out
  if(uSplit>.5){ o=vec4(min(t,1.),min(s,1.),1.,1.); return; }
  float grid=line(vP.y*62.,.8)*exp(-pow(near/.09,2.));
  vec3 c=uC*t*mix(.34,1.,on)+uC*(band*(.35+.65*rim)+grid*.55+cut*.9)+vec3(.92,.97,1.)*s*mix(.35,1.,on);
  o=vec4(c+uC*.018,1.);
}`;

let shape = null; // shared by all on one page
export const loadSuit = () => (shape ??= fetch(new URL("./suit.bin", import.meta.url)).then((r) => { if (!r.ok) throw new Error("suit.bin"); return r.arrayBuffer(); }).then((b) => {
  const h = new Uint32Array(b, 4, 5);
  return { b, nv: h[1], suit: h[2], inside: h[3], heart: h[4] };
}).catch((e) => { shape = null; throw e; }));

export class Suit3d {
  /** Null when this PC has no graphics card to draw with. `soft`: also without one (tests, the still picture). */
  static async on(canvas, { soft = false } = {}) {
    const s = await loadSuit();
    const gl = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: true, powerPreference: "low-power", failIfMajorPerformanceCaveat: !soft, preserveDrawingBuffer: soft });
    return gl ? new Suit3d(canvas, gl, s) : null;
  }

  constructor(canvas, gl, s) {
    Object.assign(this, { canvas, gl, s, lost: false, ms: null, query: null });
    this.timer = gl.getExtension("EXT_disjoint_timer_query_webgl2");
    canvas.addEventListener("webglcontextlost", () => { this.lost = true; });
    const pr = (this.pr = gl.createProgram());
    for (const [t, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, FRAG]]) { const o = gl.createShader(t); gl.shaderSource(o, src); gl.compileShader(o); gl.attachShader(pr, o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(o)); }
    gl.linkProgram(pr);
    this.u = Object.fromEntries(["uView", "uAspect", "uBreath", "uBeat", "uC", "uO", "uLevel", "uSweep", "uPass", "uSplit"].map((n) => [n, gl.getUniformLocation(pr, n)]));
    gl.bindVertexArray(gl.createVertexArray());
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(s.b, 24, s.nv * 12), gl.STATIC_DRAW);
    [[gl.SHORT, 0], [gl.BYTE, 6], [gl.UNSIGNED_BYTE, 9]].forEach(([type, at], i) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, 3, type, true, 12, at); });
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(s.b, 24 + s.nv * 12, (s.suit + s.inside + s.heart) * 6), gl.STATIC_DRAW);
  }

  /**
   * One picture. Colours are [r, g, b] from 0 to 1.
   * @param {{ yaw?: number, tilt?: number, breath?: number, beat?: number, colour: number[], organs: number[][], level?: number, sweep?: number, split?: boolean, only?: string }} v
   */
  draw(v) {
    const { gl, u, s, canvas: c } = this;
    if (this.lost) return false;
    const timed = this.measure();
    gl.viewport(0, 0, c.width, c.height);
    gl.clearColor(0, 0, 0, 0); gl.clearDepth(1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.useProgram(this.pr);
    gl.enable(gl.DEPTH_TEST); gl.enable(gl.CULL_FACE); gl.disable(gl.BLEND);
    gl.uniform4f(u.uView, v.yaw ?? 0, v.tilt ?? 0.05, 5.5, 1 / 0.985);
    gl.uniform1f(u.uAspect, c.width / c.height);
    gl.uniform1f(u.uBreath, v.breath ?? 0); gl.uniform1f(u.uBeat, v.beat ?? 0);
    gl.uniform3fv(u.uC, v.colour); gl.uniform3fv(u.uO, v.organs.flat());
    gl.uniform1f(u.uLevel, (v.level ?? 1) * 1.88 - 0.005); gl.uniform1f(u.uSweep, v.sweep ?? -9);
    gl.uniform1f(u.uSplit, v.split ? 1 : 0);
    if (v.only !== "inside") { gl.uniform1f(u.uPass, 0); gl.drawElements(gl.TRIANGLES, s.suit * 3, gl.UNSIGNED_SHORT, 0); }
    if (v.only !== "suit") {
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.uniform1f(u.uPass, 1); gl.drawElements(gl.TRIANGLES, s.inside * 3, gl.UNSIGNED_SHORT, s.suit * 6);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.drawElements(gl.TRIANGLES, s.heart * 3, gl.UNSIGNED_SHORT, (s.suit + s.inside) * 6);
    }
    if (timed) gl.endQuery(this.timer.TIME_ELAPSED_EXT);
    return true;
  }

  /** Graphics-card time of one picture, where the browser lets us read it. True: a measurement has begun. */
  measure() {
    const { gl, timer: T } = this;
    if (!T) return false;
    if (this.query) {
      if (!gl.getQueryParameter(this.query, gl.QUERY_RESULT_AVAILABLE)) return false;
      if (!gl.getParameter(T.GPU_DISJOINT_EXT)) { const ms = gl.getQueryParameter(this.query, gl.QUERY_RESULT) / 1e6; this.ms = this.ms == null ? ms : this.ms * 0.9 + ms * 0.1; }
      gl.deleteQuery(this.query);
    }
    gl.beginQuery(T.TIME_ELAPSED_EXT, (this.query = gl.createQuery()));
    return true;
  }

  /** Gives the graphics memory back. */
  end() { this.gl.getExtension("WEBGL_lose_context")?.loseContext(); this.lost = true; }
}
