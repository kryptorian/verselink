// A planet as a lit ball with a surface, at any size from a small globe down to the ground: drawn by
// the graphics card (WebGL) and copied into the map's canvas. The surface is made up from the planet's
// name and colour; it isn't the game's terrain. Ground you haven't uncovered is dark with a net.
import { planetColour } from "./artwork.js";
import { WORLDS, worldOf } from "./ground.js";
import { FINE } from "./relief.js";

/** How far the glow of the air reaches, in radii of the planet. */
const AIR = 0.3;
const VERT = `#version 300 es
in vec2 p; void main() { gl_Position = vec4(p, 0., 1.); }`;
const FRAG = `#version 300 es
precision highp float; precision highp int;
uniform vec2 origin, mid, size, flip, lat, lon; uniform float front, R, above, whole, d, high, seed, sun, fade, sea, caps, bands, glow, lights, open; uniform vec2 net;
uniform vec3 col, low, high3, top; uniform sampler2D mask, ground, ramp; uniform float heated, low0, span, slope;
uniform sampler2D hills0, hills1; uniform vec3 mid0, east0, north0, mid1, east1, north1; uniform float half0, half1, tall, deep, lift, gap, basis; uniform vec2 roll; uniform float foot;
uniform float lines, overall, veil, streak, dust, bareGround, seaAt; uniform vec3 tint, veilLow, veilHigh; uniform sampler2D guess; uniform float guessed, guessTurn;
out vec4 o;
float h(ivec3 v) { uint n = uint(v.x) * 73856093u ^ uint(v.y) * 19349663u ^ uint(v.z) * 83492791u; n = (n ^ (n >> 13)) * 1274126177u; n ^= n >> 16; return float(n & 65535u) / 65535.; }
float noise(vec3 x) {
  vec3 i = floor(x), f = x - i; f = f * f * (3. - 2. * f); ivec3 c = ivec3(i);
  return mix(mix(mix(h(c), h(c + ivec3(1,0,0)), f.x), mix(h(c + ivec3(0,1,0)), h(c + ivec3(1,1,0)), f.x), f.y),
             mix(mix(h(c + ivec3(0,0,1)), h(c + ivec3(1,0,1)), f.x), mix(h(c + ivec3(0,1,1)), h(c + ivec3(1,1,1)), f.x), f.y), f.z);
}
const vec3 SEA = vec3(.07, .19, .29), SHALLOW = vec3(.14, .33, .42);
const mat3 TURN = mat3(0., .8, .6, -.8, .36, -.48, -.6, -.48, .64);
// The heights around a place on the ball (relief.js): metres and how sure; the finer piece first.
vec2 piece(sampler2D t, vec3 w, vec3 m, vec3 e, vec3 n, float half1, out float in1) {
  vec2 v = vec2(dot(w, e), dot(w, n)); float l = length(v), a = atan(l, dot(w, m)); v = l > 1e-9 ? v / l * a / half1 : vec2(0.);
  in1 = half1 > 0. ? 1. - smoothstep(.86, .98, max(abs(v.x), abs(v.y))) : 0.;
  return in1 > 0. ? texture(t, vec2(v.x, -v.y) * .498 + .5).rg : vec2(0.);
}
vec2 rise(vec3 w) {
  float a, b; vec2 p = piece(hills0, w, mid0, east0, north0, half0, a);
  if (a >= 1.) return p;
  return mix(piece(hills1, w, mid1, east1, north1, half1, b), p, a);
}
// From the way you look at it to the planet's own directions.
vec3 turned(vec3 p) { vec2 v = vec2(p.x * roll.x + p.y * roll.y, p.y * roll.x - p.x * roll.y) * flip; float a = p.z * lat.x - v.y * lat.y; return vec3(a * lon.x - v.x * lon.y, a * lon.y + v.x * lon.x, v.y * lat.x + p.z * lat.y); }
void main() {
  vec2 at = vec2(gl_FragCoord.x, high - gl_FragCoord.y) / d + origin, q = (at - mid) / R; q.y = -q.y;
  float r = length(q), halo = r * R > R ? exp(-(r - 1.) * max(16., R / whole * 14.)) * (1. - smoothstep(.1, ${AIR} - .01, r - 1.)) : 0.; // gone before the picture ends
  vec2 L = vec2(cos(sun), -sin(sun));
  float side = .55 + .45 * dot(q / max(r, .001), L);
  vec4 air = vec4(mix(col, vec3(.45, .8, 1.), .8), 1.) * halo * .5 * side;
  float edge = clamp((1. - r) * R + .5, 0., 1.);
  float z = sqrt(max(0., 1. - r * r)); vec3 P = vec3(q, z); bool solid = (tall > foot || deep < foot) && half1 + half0 > 0. && r < 1. + max(0., tall - foot) * lift, hilly = half1 + half0 > 0.;
  if (solid && lift > 0.) {
    // Along the line of sight, from above the highest mountain down to the ground.
    float peak = 1. + max(0., tall - foot) * lift, bed = 1. + min(0., deep - foot) * lift, near = sqrt(max(0., peak * peak - r * r)), end = r < bed ? sqrt(bed * bed - r * r) : -near * .6, a = near, b = end; bool hit = false;
    // Seen from straight above a few steps are enough: as many as the ground can shift in pixels.
    float shift = r < bed ? r * (near - end) * R * d : 1e3; int steps = int(clamp(shift * .6, 2., 64.));
    for (int i = 1; i <= steps; i++) {
      float t = mix(near, end, float(i) / float(steps)); vec3 p = vec3(q, t); float l = length(p);
      if (l < 1. + (rise(turned(p / l)).x - foot) * lift + 1e-7) { b = t; hit = true; break; }
      a = t;
    }
    if (hit) for (int i = 0; i < 6; i++) { float t = (a + b) * .5; vec3 p = vec3(q, t); float l = length(p); if (l < 1. + (rise(turned(p / l)).x - foot) * lift) b = t; else a = t; }
    if (hit) { P = vec3(q, b); P /= length(P); z = P.z; edge = 1.; } else if (r >= 1.) solid = false; 
  }
  if (edge <= 0.) { o = air * fade; return; }
  vec3 w = turned(P); vec2 seenAt = solid ? mid + vec2(P.x, -P.y) * R : at; seenAt.y += above;
  // Lands and plains, the same from any height.
  float land = 0., amp = .5, f = 1.7;
  for (int i = 0; i < 6; i++) { if (R / f > 2.) land += amp * noise(w * f + seed + float(i) * 7.3); else land += amp * .5; amp *= .5; f *= 2.; }
  // Hills in whatever size suits the height you look from; fine: about the size of trees.
  float hill = 0., fine = 0.; f = 3.4; vec3 u = w;
  for (int i = 0; i < 19; i++) {
    float s = R / f, k = smoothstep(5., 14., s) * (1. - smoothstep(160., 620., s)) * pow(min(s / 110., 1.6), .45), k2 = smoothstep(3., 5., s) * (1. - smoothstep(9., 15., s));
    if (max(k, k2) > .01 && f < 1.5e6) { float n = noise(u * f + seed + 3.) - .5; hill += k * mix(n, .23 - abs(n), .6); fine += k2 * n; }
    f *= 2.; u = TURN * u; // each size lies differently, so no squares show
  }
  float t = smoothstep(.3, .72, land + hill * .05), wet = 0., shine = 0.;
  vec3 c = mix(mix(low, high3, t), top, smoothstep(.72, 1., t) * .7);
  if (bands > 0.) { float b = noise(vec3(w.z * 9. + (land - .5) * 2.2, seed, 1.)) * .7 + noise(vec3(w.z * 27. + land * 3., seed, 5.)) * .3; c = mix(low, mix(high3, top, smoothstep(.6, .8, b)), smoothstep(.25, .6, b)); }
  if (sea > 0.) { wet = 1. - smoothstep(sea - .012, sea + .012, land + hill * .03); c = mix(c, mix(vec3(.05, .2, .36), vec3(.12, .42, .58), smoothstep(sea - .14, sea, land)), wet); }
  if (caps > 0.) { float ice = smoothstep(caps - .02, caps + .02, abs(w.z) + (land - .5) * .2 + hill * .02); c = mix(c, vec3(.88, .94, .98), ice); wet *= 1. - ice; }
  if (glow > 0.) shine = 1. - smoothstep(.0, .035, abs(noise(w * 7. + seed + land) - .5) + .02 * (1. - land));
  if (lights > 0.) { vec3 g3 = abs(fract(w * 60. + .5) - .5) / fwidth(w * 60.); float street = 1. - min(min(g3.x, g3.y), min(g3.z, 1.)); c *= 1. - .22 * street; shine = step(.86, noise(floor(w * 60.) * 3.1 + seed)) * .3; }
  vec2 here = hilly ? rise(w) : vec2(0.); float over = here.x - seaAt;
  // What the player painted, with an uneven edge.
  vec4 g = texture(ground, (seenAt + vec2(hill, land - .5) * 16. + fine * 1.5) / size);
  // Land beside the water's edge (LAND in ground.js) comes in the same picture; only its red differs.
  float shoreLand = g.a > .01 ? clamp((g.r / g.a - .149) / .851, 0., 1.) * g.a : 0.;
  if (shoreLand > 0.) { g = vec4(.149, .463, .722, 1.) * (g.a - shoreLand); if (sea > 0.) c = mix(c, mix(low, high3, t), shoreLand); wet *= 1. - shoreLand; }
  float marked = 0.; // how much of it is marked water
  if (g.a > .01) {
    vec3 p = g.rgb / g.a; float blue = smoothstep(.3, .45, p.b - p.r), green = smoothstep(.04, .16, p.g - max(p.r, p.b)), hot = smoothstep(.55, .75, p.r - p.b);
    // Marked water looks like the water the heights show (water1 below), a little paler where that gets shallow.
    marked = blue * g.a; p = mix(p, mix(SEA, SHALLOW, min(.5, smoothstep(-1., 6., over) * step(.05, here.y))) * (1. + fine * .12), blue);
    c = mix(c, p * (1. + fine * green * .5 + hill * .12 * blue), g.a); wet = mix(wet, blue, g.a); shine = mix(shine, hot * (.4 + hill), g.a);
  }
  // The heatmap of heights: the made-up surface steps back, and paint stays on top.
  vec3 N = P;
  vec4 warm = heated > 0. ? vec4(texture(ramp, vec2(pow(clamp((here.x - low0) / span, 0., 1.), .85) * .996 + .002, .5)).rgb, .92 * clamp(here.y, 0., 1.)) : vec4(0.); warm.rgb *= 1. + bareGround * (hill * .9 + fine * .25);
  // Ground at sea level is water, and marking it changes nothing there, so the mark has no rim. Measured well below it, it's a dry basin: from a ship the height ends at the water.
  float water1 = bareGround * smoothstep(7., 2.5, over) * smoothstep(-25., -14., over) * step(.05, here.y) * (1. - shoreLand);
  warm.rgb = mix(warm.rgb, mix(SEA, SHALLOW, smoothstep(-1., 6., over)) * (1. + fine * .12), water1); warm = vec4(warm.rgb, warm.a * (1. - g.a * (1. - water1) * (overall > 0. ? smoothstep(.3, .45, (g.b - g.r) / max(g.a, .01)) : 1.)));
  if (heated > 0.) { c = mix(c, vec3(dot(c, vec3(.3, .55, .15))) * .55 + vec3(.01, .03, .05), .75 * (1. - g.a)); c = mix(c, warm.rgb, warm.a); wet *= mix(.25, 1., g.a); shine *= g.a; }
  if (hilly) {
    vec3 t1 = normalize(cross(vec3(0., 1., .01), P)), t2 = cross(P, t1); float e = max(half0 > 0. ? half0 / 128. : half1 / 128., 1.2 / R);
    float dx = (rise(turned(normalize(P + t1 * e))).x - rise(turned(normalize(P - t1 * e))).x) * slope / (2. * e), dy = (rise(turned(normalize(P + t2 * e))).x - rise(turned(normalize(P - t2 * e))).x) * slope / (2. * e);
    N = normalize(P - t1 * dx - t2 * dy);
  }
  c *= 1. + hill * .4 * (1. - wet * .75) * (1. - warm.a * .8);
  float bump = clamp((dFdx(hill) * L.x + dFdy(hill) * L.y) * -7. * d, -.4, .4); c *= 1. + bump * (1. - warm.a * .8) * (1. - wet * .85) * (1. - bands * .8);
  vec3 n = P; float ball = 1. - smoothstep(.55, 3., R / whole);
  vec3 S = normalize(vec3(L * .75, front)); float light = mix(1., .24 + 1. * max(0., dot(n, S)), ball);
  float slopes = 1., inked = 1., ballLight = light;
  if (hilly) {
    // Light and shade of the slopes, and lines of the same height.
    vec3 T = normalize(vec3(-.62, .5, .6)); float shade = max(0., dot(N, T)) - max(0., dot(P, T)), steep = 1. - dot(N, P);
    slopes = clamp(1. + shade * 1.5 - steep * .25, mix(.25, .6, ball), 1.75); light *= mix(slopes, 1., marked * .7); // water lies flat
    wet *= 1. - smoothstep(.0, .02, steep);
    float ink = lines, near1 = lines > 1. ? 1. : smoothstep(.004, .02, fwidth(here.x / gap));
    float few = step(max(1., gap * .3), abs(here.x)) * step(.5, here.y), f = fwidth(here.x / gap), l = abs(fract((here.x + basis) / gap + .5) - .5) / max(f, 1e-6), l5 = abs(fract((here.x + basis) / gap / 5. + .5) - .5) / max(f / 5., 1e-6);
    inked = 1. - (1. - smoothstep(.3, 1.3, l)) * .3 * ink * smoothstep(.45, .2, f) * near1 * few - (1. - smoothstep(.7, 1.8, l5)) * .4 * ink * smoothstep(1.5, .7, f) * near1 * few; c *= inked;
  }
  c += wet * ball * pow(max(0., dot(reflect(-S, n), vec3(0., 0., 1.))), 24.) * .35;
  // Unmapped: dark glass with a fine net and only a hint of relief; it ends in a bright edge.
  float seen = max(max(texture(mask, (seenAt + vec2(hill, fine) * 5.) / size).a, g.a), open), clear = smoothstep(.22, .4, seen);
  // Worked out for every point: inside the branch below cards may give nonsense at its edge.
  float slimSeen = fwidth(seen); vec2 place = vec2(asin(clamp(w.z, -1., 1.)), atan(w.y, w.x)) / net, slim = fwidth(place), big = place / 5.;
  c = (c + vec3(.02, .06, .08)) * light + shine * vec3(1., .42, .12);
  // Weather over ground nobody has been to: clouds, a sandstorm, snow or ash, thinning out towards what you know.
  float cloud = 0., storm = 0.;
  if (veil > 0.) {
    // Billows on billows, each size carried along by the wider ones; streak draws them out along the wind.
    vec3 v = w * vec3(1., 1., mix(1., 2.6, streak)); float a = .6, f = 2.6, all = 0.; vec3 push = vec3(0.);
    for (int i = 0; i < 16; i++) {
      float s = R / f * max(z, .12); if (s < 2.5) break;
      float k = a * smoothstep(2.5, 8., s) * (1. - .9 * smoothstep(500., 3000., s)), n = noise(v * f + push + seed + float(i) * 5.1);
      cloud += k * (n - .5) * 1.5; all += k; push = push * 1.4 + (vec3(n, 1. - n, n * .5) - .5) * mix(1.1, 1.8, streak); a *= s > 700. ? 1. : .62; f *= 2.03;
    }
    cloud /= max(all, .3);
    storm = smoothstep(.52, .72, noise(w * 4.3 + seed * 1.7) + cloud * .3);
  }
  float dCloud = clamp((dFdx(cloud) * L.x + dFdy(cloud) * L.y) * -9. * d, -.4, .4) * mix(.3, 1., smoothstep(.6, 3., R / whole));
  if (veil > 0.) { float wisp = cloud * 1.3 + hill * 1.1 + fine * .25; clear = smoothstep(.0, .95, seen * 1.25 - (wisp + .12) * (1. - smoothstep(.55, .85, seen)) * smoothstep(0., .2, seen)); }
  if (clear < 1.) {
    vec2 a1 = abs(fract(place + .5) - .5) / max(slim, vec2(1e-6)), a2 = abs(fract(big + .5) - .5) / max(slim / 5., vec2(1e-6));
    vec2 roomy = smoothstep(vec2(.45), vec2(.16), slim); // no lines closer than a few pixels, as near the poles
    float fineNet = max((1. - smoothstep(0., 1.1, a1.x)) * roomy.x, (1. - smoothstep(0., 1.1, a1.y)) * roomy.y);
    float dots = (1. - smoothstep(1.6, 2.6, length(a2))) * min(roomy.x, roomy.y);
    vec3 teal = vec3(.2, .82, .95), dark = vec3(.006, .022, .042) + col * .035 + teal * (.045 * max(0., hill + .1) + .05 * max(0., bump));
    if (veil > 0.) {
      vec3 sky1 = mix(veilLow, veilHigh, smoothstep(-.2, .26, cloud)); sky1 *= (1. - storm * .5) * mix(.68, 1., dust);
      if (dust > 0.) {
        // Thick mist in slow rolls, with a breath of the planet's own colour here and there.
        float roll1 = noise(w * vec3(3.2, 3.2, 6.) + seed + cloud * .9) * .6 + noise(w * vec3(9., 9., 17.) + seed * 1.3 + cloud * 1.4) * .4;
        vec3 mist = mix(veilLow, veilHigh, smoothstep(.22, .78, roll1 + cloud * .45)) * (1. - dCloud * .6);
        sky1 = mix(sky1, mix(mist, tint * dot(mist, vec3(.33)) * 1.05, smoothstep(.40, .9, noise(w * 2.1 + seed * .7) + cloud * .35) * .5), dust);
      }
      dark = mix(dark, sky1 * (1. + dCloud * 1.3), mix(.95, 1., dust)); teal *= .5;
    }
    if (guessed > 0.) {
      // What this ground may be (guess.js), through the mist: the outlines are rough, so the coast in between is made up.
      float la = asin(clamp(w.z, -1., 1.)) * flip.y, lo = atan(w.y, w.x) * flip.x - guessTurn;
      vec4 e = texture(guess, vec2(fract(lo / 6.2831853 + .5), .5 - la / 3.14159265));
      if (e.a > .004) {
        float rough1 = (land - .5) * 9. + (noise(w * 13. + seed) - .5) * 3.4 + (noise(w * 31. + seed * 1.9) - .5) * 2.6 + (noise(w * 67. + seed * .6) - .5) * 1.7 + hill * .8, out1 = (e.r - .5) * 24. + rough1;
        float sea1 = smoothstep(-.16, .16, out1), dry = clamp(.5 + (land - .5) * 1.5 + hill * .5, 0., 1.), red = smoothstep(.25, .8, e.g + (land - .5) * .9 + hill * .25), lush = smoothstep(.2, .8, e.b + (.5 - land) * .8);
        vec3 soil1 = mix(vec3(.30, .28, .20), vec3(.47, .41, .30), dry); soil1 = mix(soil1, mix(vec3(.19, .27, .17), vec3(.31, .36, .22), dry), lush * .8); soil1 = mix(soil1, mix(vec3(.50, .28, .17), vec3(.80, .47, .30), dry), red);
        soil1 *= 1. + hill * .7 + bump * 1.2; soil1 = mix(soil1, vec3(.52, .47, .34), smoothstep(-.9, -.1, out1) * .35);
        vec3 water2 = mix(vec3(.10, .30, .38), vec3(.035, .13, .22), smoothstep(0., 3.2, out1)) * (1. + hill * .12);
        // Paler than what you know, and drifts of mist stay over it.
        vec3 u1 = TURN * w, u2 = TURN * u1; u1 += (vec3(noise(u2 * 5. + seed), noise(u2 * 5. + seed + 9.), noise(u2 * 5. + seed + 17.)) - .5) * .42;
        float drift = noise(u1 * 3.6 + seed * 2.3) * .55 + noise(u2 * 8.3 + u1 * 2. + seed) * .3 + noise(u1 * 19. + seed) * .15 - .5;
        float wisp1 = smoothstep(-.1, .24, cloud * .8 + drift * .8), sure1 = smoothstep(.05, .95, e.a + (drift * 1.6 + cloud * .5) * (1. - abs(e.a * 2. - 1.)));
        vec3 g1 = mix(soil1, water2, sea1); g1 = mix(vec3(dot(g1, vec3(.3, .55, .15))), g1, .82);
        dark = mix(dark, g1, sure1 * guessed * mix(.76, .16, wisp1));
      }
    }
    dark = dark * mix(1., light, mix(.5, .8, veil)) + teal * (fineNet * .13 + dots * .5);
    float rim = (1. - smoothstep(.8, 3.5, abs(seen - .24) / max(slimSeen, 1e-5) / d)) * step(.02, seen);
    // Measured ground beyond what you uncovered shows too, the fainter the further from a measured place.
    if (veil > 0.) {
      // What you know stands out from it in one piece and in full colour, with a soft light around.
      float sure = smoothstep(.34, .62, warm.a - cloud * .16 - hill * .5), known = max(clear, sure), lit = max(ballLight, .62) * mix(slopes, 1., water1), lay = smoothstep(.02, .3, warm.a);
      vec3 full = warm.rgb * 1.22; full = mix(vec3(dot(full, vec3(.3, .55, .15))), full, 1.25) * lit * mix(inked, 1., water1);
      // Uncovered, but no height known: the ground of a middling height, quieter.
      vec3 plain1 = heated > 0. ? mix(mix(vec3(.30, .42, .50), texture(ramp, vec2(.45, .5)).rgb, bareGround) * lit * (.75 + hill * .8), c, .35 + .65 * step(.05, g.a)) : c * max(1., lit / max(light, .05));
      c = mix(mix(dark, mix(plain1, full, lay), known), mix(plain1, mix(full, c, max(.35, g.a)), lay), clear);
      c += vec3(.30, .82, 1.) * smoothstep(0., .5, max(warm.a - hill * .3, seen)) * (1. - smoothstep(.3, 1., known)) * .23 * (1. - open);
    } else c = mix(mix(dark, warm.rgb * light, warm.a * .85), c, clear) + teal * rim * .75 * (1. - veil) * (1. - open) * (1. - warm.a * .6);
  }
  c += vec3(.35, .75, 1.) * pow(1. - z, 3.) * .3 * side * ball;
  o = mix(air, vec4(c, 1.), edge) * fade;
}`;

let gl = null, uni = null, texs = null, failed = false, loaded = [null, null];
function start() {
  if (gl || failed) return !!gl;
  const canvas = document.createElement("canvas"), g = canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false });
  if (!g) { failed = true; return false; }
  const prog = g.createProgram();
  for (const [type, text] of [[g.VERTEX_SHADER, VERT], [g.FRAGMENT_SHADER, FRAG]]) { const s = g.createShader(type); g.shaderSource(s, text); g.compileShader(s); g.attachShader(prog, s); }
  g.bindAttribLocation(prog, 0, "p"); g.linkProgram(prog);
  if (!g.getProgramParameter(prog, g.LINK_STATUS)) { console.warn("Planet drawing:", g.getProgramInfoLog(prog)); failed = true; return false; }
  g.useProgram(prog);
  g.bindBuffer(g.ARRAY_BUFFER, g.createBuffer()); g.bufferData(g.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), g.STATIC_DRAW); g.enableVertexAttribArray(0); g.vertexAttribPointer(0, 2, g.FLOAT, false, 0, 0);
  // Heights need the fine steps of 32 bits; cards that can't blend between those get 16.
  deepTex = g.getExtension("OES_texture_float_linear") ? g.RG32F : g.RG16F; loaded = [null, null];
  guessIn = null;
  texs = [0, 1, 2, 3, 4, 5].map((n) => {
    const t = g.createTexture(); g.activeTexture(g.TEXTURE0 + n); g.bindTexture(g.TEXTURE_2D, t);
    for (const [k, v] of [[g.TEXTURE_MIN_FILTER, g.LINEAR], [g.TEXTURE_MAG_FILTER, g.LINEAR], [g.TEXTURE_WRAP_S, g.CLAMP_TO_EDGE], [g.TEXTURE_WRAP_T, g.CLAMP_TO_EDGE]]) g.texParameteri(g.TEXTURE_2D, k, v);
    return t;
  });
  g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  uni = Object.fromEntries(["origin", "mid", "size", "front", "above", "whole", "R", "d", "high", "seed", "sun", "fade", "flip", "lat", "lon", "col", "low", "high3", "top", "sea", "caps", "bands", "glow", "lights", "open", "net", "mask", "ground", "ramp", "heated", "low0", "span", "slope", "hills0", "hills1", "mid0", "east0", "north0", "half0", "mid1", "east1", "north1", "half1", "tall", "deep", "lift", "gap", "basis", "roll", "foot", "lines", "overall", "veil", "streak", "dust", "bareGround", "seaAt", "tint", "veilLow", "veilHigh", "guess", "guessed", "guessTurn"].map((n) => [n, g.getUniformLocation(prog, n)]));
  // The card was reset (driver update, sleep): made anew at the next drawing.
  canvas.addEventListener("webglcontextlost", () => { gl = null; });
  gl = g;
  return true;
}
let deepTex = 0, guessIn = null;
// Where the processor has to do the card's work, big pictures are drawn with fewer points.
let quality = 1, drawn = 0;
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
/** What hides the ground you haven't been to, by the kind of planet: clouds with darker storms, sand, snow or
 *  ash; `streak`: drawn out along the wind. Worlds without weather lie under thick mist (`dust`) with a bit of
 *  the planet's own colour. */
const VEILS = {
  green: { low: "#5f7480", high: "#dbe4e8" }, ocean: { low: "#587384", high: "#dfe9ee" }, ice: { low: "#7f96a8", high: "#eef5f9", streak: 0.5 }, city: { low: "#4d5158", high: "#a39c92" },
  rock: { low: "#333e58", high: "#7887a8", dust: 1, streak: 0.25 }, barren: { low: "#363f4c", high: "#808c9c", dust: 1, streak: 0.25 }, gas: { low: "#4a3a34", high: "#b79c86", streak: 1 },
  desert: { low: "#7a5128", high: "#d9ab6a", streak: 1 }, lava: { low: "#1c1717", high: "#665650", streak: 0.4 },
};
const NONE = new Uint8Array(4);
const seedOf = (name) => [...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 997, 7) / 9.7;

/** Whether there is a graphics card to draw it. */
export const canPaint = () => start();
/**
 * Paints a planet on the canvas `c` of `W` x `H` map pixels, `d` canvas pixels to each: its middle x, y
 * and radius r; `face`: the { lat, lon } in the middle; `sx`, `sy`: -1 mirrors that way; `sun`: the
 * direction the light comes from on the map, `front`: how much of it from your side; `mask`: a canvas that covers the map, opaque where the
 * ground is uncovered, `below` high (both may go on `above` pixels over the map and as far as `below` down); `ground`: one with the player's paint (ground.js), both of any resolution; `heat`: { ramp, low, span, plain, sea }, the colours by height (heights.js), the lowest in metres over the base; `world`: the kind of planet;
 * `open`: 1 shows it all as if uncovered; `net`: the fine lines on unmapped ground, in radians. `relief`: hills that
 * stand up: { pieces (relief.js), lift: radii per metre, slope: the same for light and shade only, gap: metres between lines,
 * base: the height of the ball, foot: the height over it that lies on the ball now };
 * `heights`: the heatmap lies over the paint too, all but water; `weather`: clouds and storms over ground you haven't uncovered, on planets that have an atmosphere;
 * `lines`: how strong lines of the same height are; `roll`: the map turned around its middle, radians. `fine`: with that share of the points, while it moves.
 * `guess`: { picture (guess.js), turn, much }: land and seas as they may be, through the mist where you haven't been.
 * False: no graphics card for it.
 */
export function paintSphere(c, { fine = 1, W, H, above = 0, below = H, d, x, y, r, name, face, roll = 0, sx = 1, sy = 1, sun = -2.2, front = 0.72, mask = null, ground = null, heat = null, world = "", open = 0, net = [Math.PI / 60, Math.PI / 60], relief = null, heights = false, weather = false, lines = 1, alpha = 1, guess = null }) {
  const out = r * (1 + AIR), l = Math.max(0, Math.floor(x - out)), t = Math.max(0, Math.floor(y - out)), w = Math.min(W, x + out) - l, h = Math.min(H, y + out) - t;
  if (w <= 0 || h <= 0 || alpha <= 0) return true;
  if (!start()) return false;
  d *= quality * fine;
  const began = performance.now(), g = gl, cw = Math.ceil(w * d), chh = Math.ceil(h * d);
  if (g.canvas.width < cw || g.canvas.height < chh) { g.canvas.width = Math.max(g.canvas.width, cw); g.canvas.height = Math.max(g.canvas.height, chh); }
  g.viewport(0, 0, cw, chh);
  g.clear(g.COLOR_BUFFER_BIT); // nothing of the last planet at the edges of this one
  [mask, ground, heat?.ramp].forEach((pic, i) => {
    const n = i < 2 ? i : 4;
    g.activeTexture(g.TEXTURE0 + n); g.bindTexture(g.TEXTURE_2D, texs[n]);
    if (pic) g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, g.RGBA, g.UNSIGNED_BYTE, pic); else g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, 1, 1, 0, g.RGBA, g.UNSIGNED_BYTE, NONE);
  });
  g.uniform1i(uni.mask, 0); g.uniform1i(uni.ground, 1); g.uniform1i(uni.ramp, 4); g.uniform1f(uni.heated, heat ? 1 : 0); g.uniform1f(uni.bareGround, heat?.plain ? 1 : 0); g.uniform1f(uni.seaAt, heat?.sea ?? -1e9); g.uniform1f(uni.low0, heat?.low ?? 0); g.uniform1f(uni.span, heat?.span ?? 1);
  const col = rgb(planetColour(name)), w1 = WORLDS[worldOf(name, world)], mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
  // A kind of planet keeps some of the planet's own colour, so two deserts differ.
  const [low, high3, top] = w1 ? [mix(rgb(w1.low), col, 0.12), mix(rgb(w1.high), col, 0.3), rgb(w1.top)] : [[col[0] * 0.3, col[1] * 0.34, col[2] * 0.42], col, mix(col, [1, 1, 1], 0.4)];
  g.uniform3f(uni.low, ...low); g.uniform3f(uni.high3, ...high3); g.uniform3f(uni.top, ...top);
  for (const k of ["sea", "caps", "bands", "glow", "lights"]) g.uniform1f(uni[k], w1?.[k] ?? 0);
  g.uniform2f(uni.origin, l, t); g.uniform2f(uni.mid, x, y); g.uniform2f(uni.size, W, above + below); g.uniform1f(uni.above, above); g.uniform1f(uni.whole, H); g.uniform2f(uni.flip, sx, sy); g.uniform2f(uni.roll, Math.cos(roll), Math.sin(roll));
  g.uniform2f(uni.lat, Math.cos(face.lat), Math.sin(face.lat)); g.uniform2f(uni.lon, Math.cos(face.lon), Math.sin(face.lon)); g.uniform3f(uni.col, ...col);
  for (const [k, v] of [["R", r], ["d", d], ["high", chh], ["seed", seedOf(name)], ["sun", sun], ["front", front], ["fade", alpha]]) g.uniform1f(uni[k], v);
  const hills = relief?.pieces ?? [];
  [0, 1].forEach((n) => {
    const p = hills[n];
    g.uniform1i(uni[`hills${n}`], 2 + n); g.uniform1f(uni[`half${n}`], p?.half ?? 0);
    if (!p) return;
    for (const k of ["mid", "east", "north"]) g.uniform3f(uni[k + n], p[k].x, p[k].y, p[k].z);
    if (loaded[n] === p) return;
    g.activeTexture(g.TEXTURE2 + n); g.bindTexture(g.TEXTURE_2D, texs[2 + n]);
    g.texImage2D(g.TEXTURE_2D, 0, deepTex, FINE, FINE, 0, g.RG, g.FLOAT, p.data);
    loaded[n] = p;
  });
  // Close up only the piece around you counts, so the way down to the ground is short.
  const seen = hills[0]?.half < 0.3 ? hills.slice(0, 1) : hills;
  g.uniform1f(uni.tall, Math.max(0, ...seen.map((p) => p.high))); g.uniform1f(uni.deep, Math.min(0, ...seen.map((p) => p.low))); g.uniform1f(uni.foot, relief?.foot ?? 0); g.uniform1f(uni.lines, lines); g.uniform1f(uni.overall, heights ? 1 : 0);
  const air = weather ? VEILS[worldOf(name, world)] ?? VEILS.rock : null, own = (hex) => rgb(hex ?? "#000000"), grey = (col[0] + col[1] + col[2]) / 3 || 1;
  g.uniform3f(uni.tint, ...mix([1.05, 0.92, 1.03], col.map((x) => x / grey), 0.3));
  g.uniform1f(uni.veil, air ? 1 : 0); g.uniform1f(uni.streak, air?.streak ?? 0); g.uniform1f(uni.dust, air?.dust ?? 0); g.uniform3f(uni.veilLow, ...own(air?.low)); g.uniform3f(uni.veilHigh, ...own(air?.high));
  g.uniform1f(uni.lift, relief?.lift ?? 0); g.uniform1f(uni.slope, relief?.slope ?? relief?.lift ?? 0); g.uniform1f(uni.gap, relief?.gap ?? 100); g.uniform1f(uni.basis, relief ? relief.base % (relief.gap * 5) : 0);
  g.uniform1i(uni.guess, 5); g.uniform1f(uni.guessed, guess?.much ?? 0); g.uniform1f(uni.guessTurn, guess?.turn ?? 0);
  if (guess && guessIn !== guess.picture) {
    const p = guessIn = guess.picture;
    g.activeTexture(g.TEXTURE5); g.bindTexture(g.TEXTURE_2D, texs[5]); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    g.texImage2D(g.TEXTURE_2D, 0, g.RGBA, p.W, p.H, 0, g.RGBA, g.UNSIGNED_BYTE, p.data); g.pixelStorei(g.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  }
  g.uniform1f(uni.open, open); g.uniform2f(uni.net, ...net);
  g.drawArrays(g.TRIANGLES, 0, 3);
  c.drawImage(g.canvas, 0, g.canvas.height - chh, cw, chh, l, t, cw / d, chh / d);
  if (++drawn > 4 && performance.now() - began > 90) quality = Math.max(0.5, quality * 0.75);
  return true;
}

/** Which side of each planet you saw last, so it looks the same on the way in and out: name -> { lat, lon }. */
const sides = new Map();
export const sideOf = (name) => sides.get(name) ?? { lat: 0.35, lon: 0 };
export const keepSide = (name, face) => sides.set(name, { ...face });
