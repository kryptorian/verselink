// The hologram deck: a star system lying on a round table, seen from above and in front. The picture is
// worked out by the graphics card once, whenever something changes, and then stands still, so it costs nothing
// while you play. Pilots and words are drawn over it with the same view. All of it is our own drawing.

/** Where the camera stands, so that the table fills the free part of the window, wide or tall. */
export function view(hole) {
  const [x, y, w, h] = hole, D = 37, RING = 15.6;
  let best = null;
  for (let deg = 24; deg <= 50; deg += 2) {
    const e = deg * Math.PI / 180, S = Math.sin(e), C = Math.cos(e);
    // Across, up and away from the camera, for a point on or over the table.
    const see = (px, py, pz) => [px, py * C - pz * S, D - py * S - pz * C];
    let l = 1e9, r = -1e9, t = -1e9, b = 1e9;
    for (let i = 0; i < 48; i++) for (const up of [0, 2]) {
      const a = i * Math.PI / 24, [cx, cy, z] = see(RING * Math.cos(a), up, RING * Math.sin(a));
      l = Math.min(l, cx / z); r = Math.max(r, cx / z); t = Math.max(t, cy / z); b = Math.min(b, cy / z);
    }
    const f = Math.min(w / (r - l), h / (t - b)), waste = Math.abs(Math.log((w / (r - l)) / (h / (t - b))));
    if (!best || waste < best.waste - 1e-6) best = { waste, f, S, C, D, ox: x + w / 2 - f * (l + r) / 2, oy: y + h / 2 + f * (t + b) / 2, see };
  }
  const { f, ox, oy, see } = best;
  /** Table coordinates (x to the right, z towards you, y up) to the window; k is how big one unit is there. */
  best.at = (px, py, pz) => { const [a, b, z] = see(px, py, pz); return [ox + f * a / z, oy - f * b / z, f / z]; };
  return best;
}

const MAX = 14;
const FRAG = `#version 300 es
precision highp float; out vec4 o;
uniform vec2 res; uniform vec4 cam; uniform vec3 dir; uniform float px; uniform int n; uniform vec4 pl[${MAX}]; uniform vec3 pc[${MAX}]; uniform float belt; uniform vec3 sunc; uniform vec3 neb;
float h3(vec3 p){p=fract(p*vec3(.1031,.1030,.0973));p+=dot(p,p.yxz+33.33);return fract((p.x+p.y)*p.z);}
float n3(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*f*(f*(f*6.-15.)+10.);return mix(mix(mix(h3(i),h3(i+vec3(1,0,0)),f.x),mix(h3(i+vec3(0,1,0)),h3(i+vec3(1,1,0)),f.x),f.y),mix(mix(h3(i+vec3(0,0,1)),h3(i+vec3(1,0,1)),f.x),mix(h3(i+vec3(0,1,1)),h3(i+vec3(1,1,1)),f.x),f.y),f.z);}
float fb(vec3 p){float a=.5,s=0.;for(int i=0;i<5;i++){s+=a*n3(p);p=p*2.03+vec3(1.7,9.2,3.1);a*=.5;}return s;}
float ln(float v,float w,float d){return 1.-smoothstep(w-.5,w+.8,abs(fract(v-.5)-.5)/max(d,1e-5));}
float band(float d,float w){return 1.-smoothstep(w,w*2.2+.012,abs(d));}
float ball(vec3 ro,vec3 rd,vec4 s){vec3 q=ro-s.xyz;float b=dot(q,rd),c=dot(q,q)-s.w*s.w,h=b*b-c;return h<0.?-1.:-b-sqrt(h);}
float near(vec3 ro,vec3 rd,vec3 c){vec3 q=c-ro;return length(q-rd*dot(q,rd));}
vec3 deck(vec2 p,float px1){float R=length(p),a=atan(-p.y,p.x);float dR=px1,da=px1/max(R,.3);
 float fade=exp(-pow(R/20.5,4.));
 float g=ln(R/2.,.4,dR/2.)*.17+ln(R*2.,.2,dR*2.)*.03*smoothstep(26.,4.,R)+ln(a*5.7296,.3,da*5.7296)*.10*smoothstep(1.,5.,R);
 float rim=band(R-18.,.018)*.75+band(R-18.5,.006)*.4+step(abs(R-18.75),.16)*(1.-smoothstep(0.,.16,abs(fract(a*28.648)-.5)))*.4+step(abs(R-18.95),.36)*(1.-smoothstep(0.,.07,abs(fract(a*5.7296)-.5)))*.7;
 vec3 c=vec3(.16,.72,1.)*(g+rim)*fade+neb*pow(fb(vec3(p*.16,2.)),2.4)*.8*exp(-pow(R/16.,2.))+vec3(0.,.036,.056)*exp(-pow(R/18.,8.));
 for(int i=0;i<n;i++){float r=length(pl[i].xz);c+=vec3(.25,.68,1.)*band(R-r,.012+px1*.35)*.5;
  float t=mod(atan(-pl[i].z,pl[i].x)-a,6.28318);c+=pc[i]*band(R-r,.03+px1*.35)*pow(max(1.-t/1.15,0.),1.5)*.8;
  c+=pc[i]*band(length(p-pl[i].xz)-pl[i].w*1.55,.016+px1*.3)*.5;}
 // Dust, and the asteroid belt where the system has one.
 for(int k=0;k<2;k++){vec2 q=p*(k==0?7.5:11.),i=floor(q);float r=h3(vec3(i,float(k)+3.));vec2 f=fract(q)-.5-(vec2(h3(vec3(i,8.)),h3(vec3(i,9.)))-.5)*.6;
  float d=exp(-pow(R/15.,4.))*.035+(belt>0.?exp(-pow((R-belt)/.62,2.))*.62:0.);c+=vec3(.42,.82,1.)*step(r,d)*(1.-smoothstep(.10,.2+px1*2.,length(f)))*(.25+h3(vec3(i,5.))*.6);}
 return c;}
void main(){vec2 s=vec2(gl_FragCoord.x,res.y-gl_FragCoord.y)*px;float S=dir.x,C=dir.y,D=dir.z;vec3 ro=vec3(0.,D*S,D*C);
 vec2 u=vec2(s.x-cam.x,cam.y-s.y)/cam.z;vec3 rd=normalize(vec3(u.x,u.y*C-S,-u.y*S-C));vec3 col=vec3(.004,.018,.036);
 vec2 g=vec2(floor(s/2.2));float st=h3(vec3(g,1.));col+=vec3(.6,.8,1.)*step(.9985,st)*h3(vec3(g,2.))*.35;
 if(rd.y<-.02){float t=-ro.y/rd.y;vec3 p=ro+rd*t;col+=deck(p.xz,t/cam.z/max(-rd.y,.15)*.75);
  float u2=(-1.4-ro.y)/rd.y;float R=length((ro+rd*u2).xz);col+=vec3(.08,.4,.6)*(band(R-18.,.03)*.35+(1.-smoothstep(0.,.35,abs(R-18.)))*.08);}
 vec3 sun=vec3(0.,.5,0.);float d=near(ro,rd,sun);col+=sunc*(vec3(1.,.66,.34)*(pow(max(1.-d/4.6,0.),3.4)*.85)+vec3(1.,.86,.62)*pow(max(1.-d/1.9,0.),2.)*.6);
 float t=ball(ro,rd,vec4(sun,.95));if(t>0.){vec3 q=(ro+rd*t-sun)/.95;float e=pow(1.-max(dot(q,-rd),0.),2.);col=mix(mix(vec3(1.,.64,.24),vec3(1.,.95,.8),smoothstep(.3,.62,fb(q*4.))),vec3(1.,.72,.32),e*.6)*sunc;}
 float bt=t>0.?t:1e9;for(int i=0;i<n;i++){float dd=near(ro,rd,pl[i].xyz);col+=pc[i]*pow(max(1.-dd/(pl[i].w*2.6),0.),3.)*.55;
  float q0=ball(ro,rd,pl[i]);if(q0>0.&&q0<bt){bt=q0;vec3 q=(ro+rd*q0-pl[i].xyz)/pl[i].w;float f=fb(q*3.+float(i)*7.3),e=pow(1.-max(dot(q,-rd),0.),1.8),w=q0/cam.z/pl[i].w;
   float con=ln(f*9.,.35,w*9.*2.2)*.5,lat=ln(q.y*7.,.35,w*7.)*.22,day=.35+.65*smoothstep(-.3,.7,dot(q,normalize(vec3(-.4,.6,.6))));col=pc[i]*(.10+f*.42*day+(con+lat)*day+e*1.25);}}
 col=mix(col,vec3(1.),max(max(col.r,max(col.g,col.b))-1.,0.)*.25);o=vec4(col+(h3(vec3(gl_FragCoord.xy,1.))-.5)*.008,1.);}`;

let gl = null, prog = null, tried = false;
function start(canvas) {
  tried = true;
  gl = canvas.getContext("webgl2", { alpha: false, antialias: false, preserveDrawingBuffer: true, powerPreference: "low-power" });
  if (!gl) return false;
  const sh = (t, s) => { const x = gl.createShader(t); gl.shaderSource(x, s); gl.compileShader(x); if (!gl.getShaderParameter(x, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(x)); return x; };
  prog = gl.createProgram();
  gl.attachShader(prog, sh(gl.VERTEX_SHADER, "#version 300 es\nin vec2 a;void main(){gl_Position=vec4(a,0,1);}"));
  gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, FRAG));
  gl.bindAttribLocation(prog, 0, "a");
  gl.linkProgram(prog);
  gl.useProgram(prog);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  return true;
}

let last = "";
/** Draws the table. False if this PC can't, and then the page draws plain orbits instead. */
export function draw(canvas, cam, W, H, zoom, planets, belt, star) {
  const key = JSON.stringify([W, H, zoom, devicePixelRatio, cam.f, cam.ox, cam.oy, cam.S, planets, belt, star]);
  if (key === last && gl && !gl.isContextLost()) return true;
  try {
    if (!tried) {
      canvas.addEventListener("webglcontextlost", (e) => e.preventDefault());
      canvas.addEventListener("webglcontextrestored", () => { tried = false; last = ""; canvas.dispatchEvent(new Event("redraw")); });
      start(canvas);
    }
    if (!gl || gl.isContextLost()) return false;
    const q = Math.min(zoom * devicePixelRatio, 3000 / W, 2000 / H);
    canvas.width = Math.round(W * q); canvas.height = Math.round(H * q);
    gl.viewport(0, 0, canvas.width, canvas.height);
    const u = (n) => gl.getUniformLocation(prog, n), l = planets.slice(0, MAX), pad = (a, k) => new Float32Array(MAX * k).fill(0).map((_, i) => a[i] ?? 0);
    gl.uniform2f(u("res"), canvas.width, canvas.height);
    gl.uniform1f(u("px"), 1 / q);
    gl.uniform4f(u("cam"), cam.ox, cam.oy, cam.f, 0);
    gl.uniform3f(u("dir"), cam.S, cam.C, cam.D);
    gl.uniform1i(u("n"), l.length);
    gl.uniform4fv(u("pl"), pad(l.flatMap((p) => [p.x, p.y, p.z, p.r]), 4));
    gl.uniform3fv(u("pc"), pad(l.flatMap((p) => p.c), 3));
    gl.uniform1f(u("belt"), belt);
    gl.uniform3fv(u("sunc"), star.sun);
    gl.uniform3fv(u("neb"), star.mist);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    last = key;
    return true;
  } catch (e) { console.warn("deck", e); gl = null; return false; }
}
