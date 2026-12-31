// The whole picture path. Working colors are gamma-coded YCoCg while cleaning and linear light for everything a lens does.
struct P {
  src: vec2f, out: vec2f,
  view: vec4f,          // left, top, width, height of the crop, in source fractions
  noise: vec4f,         // luma sigma, chroma sigma, spatial amount, most frames to average
  a: vec4f,             // blocks, detail, fine detail, skin
  gain: vec4f,          // white balance times exposure, contrast
  b: vec4f,             // blur radius in output pixels, highlight glow, depth amount, edge
  c: vec4f,             // room gain, room saturation, face fill, saturation
  shadow: vec4f,        // tint, black lift
  high: vec4f,          // tint, grade saturation
  lens: vec4f,          // bloom, vignette, grain, time
  d: vec4f,             // depth of the person, has matte, has depth, wipe position
  e: vec4f,             // mirror, first frame, input matrix, strength
  face: vec4f,          // left, top, width, height of the redrawn part, in source fractions
  more: vec4f,          // how much of that part to show, 1 when it was drawn for the last picture
};
@group(0) @binding(0) var t0: texture_2d<f32>;
@group(0) @binding(1) var t1: texture_2d<f32>;
@group(0) @binding(2) var t2: texture_2d<f32>;
@group(0) @binding(3) var t3: texture_2d<f32>;
@group(0) @binding(4) var t4: texture_2d<f32>;
@group(0) @binding(5) var o0: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var samp: sampler;
@group(0) @binding(7) var<uniform> p: P;
@group(0) @binding(8) var<storage, read_write> buf: array<u32>;
@group(0) @binding(9) var<storage, read_write> fbuf: array<f32>;
override FORMAT: u32 = 0u;
override STEP: f32 = 1.0;
override MODE: u32 = 0u;

fn at(t: texture_2d<f32>, q: vec2i) -> vec4f { let m = vec2i(textureDimensions(t)) - 1; return textureLoad(t, clamp(q, vec2i(0), m), 0); }
fn to_ycc(c: vec3f) -> vec3f { return vec3f(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * (c.r - c.b), 0.5 * c.g - 0.25 * (c.r + c.b)); }
fn from_ycc(c: vec3f) -> vec3f { let t = c.x - c.z; return vec3f(t + c.y, c.x + c.z, t - c.y); }
fn lin(c: vec3f) -> vec3f { let v = max(c, vec3f(0.0)); return select(pow((v + 0.055) / 1.055, vec3f(2.4)), v / 12.92, v <= vec3f(0.04045)); }
fn gam(c: vec3f) -> vec3f { let v = max(c, vec3f(0.0)); return select(1.055 * pow(v, vec3f(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3f(0.0031308)); }
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn hash(q: vec3f) -> f32 { var v = fract(q * vec3f(0.1031, 0.1030, 0.0973)); v += dot(v, v.yzx + 33.33); return fract((v.x + v.y) * v.z); }

// ---- reading what the camera sent ----
// e.z: 1 for the colors of HD video, plus 2 when the full range of values is used.
fn yuv(y: f32, u: f32, v: f32) -> vec3f {
  let full = p.e.z > 1.5; let l = select((y - 16.0 / 255.0) * 255.0 / 219.0, y, full); let cb = (u - 0.50196) * select(255.0 / 224.0, 1.0, full); let cr = (v - 0.50196) * select(255.0 / 224.0, 1.0, full);
  if (p.e.z == 1.0 || p.e.z == 3.0) { return vec3f(l + 1.5748 * cr, l - 0.18733 * cb - 0.46813 * cr, l + 1.8556 * cb); }
  return vec3f(l + 1.402 * cr, l - 0.344136 * cb - 0.714136 * cr, l + 1.772 * cb);
}
fn pixel(q0: vec2i) -> vec3f {
  let q = clamp(q0, vec2i(0), vec2i(p.src) - 1);
  if (FORMAT == 0u) { return textureLoad(t0, q, 0).rgb; }
  if (FORMAT == 1u) { let uv = textureSampleLevel(t1, samp, (vec2f(q) + 0.5) / p.src, 0.0); return yuv(textureLoad(t0, q, 0).r, uv.r, uv.g); }
  if (FORMAT == 3u) { let uv = (vec2f(q) + 0.5) / p.src; return yuv(textureLoad(t0, q, 0).r, textureSampleLevel(t1, samp, uv, 0.0).r, textureSampleLevel(t2, samp, uv, 0.0).r); }
  let s = textureLoad(t0, vec2i(q.x / 2, q.y), 0); return yuv(select(s.r, s.b, (q.x & 1) == 1), s.g, s.a);
}
@compute @workgroup_size(8, 8) fn ingest(@builtin(global_invocation_id) id: vec3u) {
  let q = vec2i(id.xy); if (any(vec2f(id.xy) >= p.src)) { return; }
  let c = to_ycc(pixel(q)); var r = c;
  // Compression works in squares of 8. A small step exactly on their border is a leftover of that, not part of the scene.
  if ((FORMAT == 0u || FORMAT == 3u) && p.a.x > 0.0) {
    for (var k = 0; k < 2; k++) {
      let d = select(vec2i(0, 1), vec2i(1, 0), k == 0); let i = select(q.y, q.x, k == 0) & 7;
      if (i == 7 || i == 0) {
        let s = select(d, -d, i == 0); let n = to_ycc(pixel(q + s)); let inner = to_ycc(pixel(q - s)); let far = to_ycc(pixel(q + 2 * s));
        let jump = abs(n.x - c.x); let calm = max(abs(inner.x - c.x), abs(far.x - n.x));
        let w = p.a.x * (1.0 - smoothstep(0.03, 0.09, jump)) * (1.0 - smoothstep(0.6, 1.6, calm / max(jump, 1e-4)));
        r += (n - c) * 0.35 * w;
      }
    }
  }
  textureStore(o0, q, vec4f(r, 1.0));
}

// ---- following motion ----
@compute @workgroup_size(8, 8) fn shrink(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n); let e = 0.5 / vec2f(textureDimensions(t0));
  let c = textureSampleLevel(t0, samp, uv + e * vec2f(-1.0, -1.0), 0.0) + textureSampleLevel(t0, samp, uv + e * vec2f(1.0, -1.0), 0.0) + textureSampleLevel(t0, samp, uv + e * vec2f(-1.0, 1.0), 0.0) + textureSampleLevel(t0, samp, uv + e, 0.0);
  textureStore(o0, vec2i(id.xy), c * 0.25);
}
fn miss(q: vec2i, v: vec2i) -> f32 { var s = 0.0; for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) { let k = q + vec2i(x, y); let a = at(t0, k).xyz; let b = at(t1, k + v).xyz; s += abs(a.x - b.x) + 0.5 * (abs(a.y - b.y) + abs(a.z - b.z)); } } return s; }
// STEP is how many source pixels one pixel of this level covers. MODE 0 searches widely, 1 refines the coarser answer.
@compute @workgroup_size(8, 8) fn flow(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let q = vec2i(id.xy); let still = miss(q, vec2i(0)); var best = vec2i(0); 
  // Standing still wins ties, otherwise noise makes a quiet wall crawl.
  let bonus = 25.0 * (0.25 * p.noise.x / sqrt(STEP) + 0.0015); var cost = still - bonus;
  if (MODE == 0u) { for (var y = -4; y <= 4; y++) { for (var x = -4; x <= 4; x++) { let v = vec2i(x, y); let m = miss(q, v) + 0.01 * length(vec2f(v)); if (m < cost) { cost = m; best = v; } } } }
  else {
    for (var k = 0; k < 5; k++) {
      let o = array<vec2i, 5>(vec2i(0), vec2i(1, 0), vec2i(-1, 0), vec2i(0, 1), vec2i(0, -1))[k];
      let v = vec2i(round(at(t2, q / 2 + o).xy / STEP)); if (all(v == best) || all(v == vec2i(0))) { continue; } let m = miss(q, v); if (m < cost) { cost = m; best = v; }
    }
    let c = best; for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let v = c + vec2i(x, y); if (x == 0 && y == 0) { continue; } let m = miss(q, v); if (m < cost) { cost = m; best = v; } } }
  }
  textureStore(o0, q, vec4f(vec2f(best) * STEP, cost / 25.0, 1.0));
}
// Last step below one pixel: solves for the small shift that explains the remaining difference.
@compute @workgroup_size(8, 8) fn polish(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let q = vec2i(id.xy); 
  // Median of the neighbours first, so a single wrong block cannot tear the picture.
  var vx: array<f32, 9>; var vy: array<f32, 9>; for (var i = 0; i < 9; i++) { let f = at(t2, q + vec2i(i % 3 - 1, i / 3 - 1)); vx[i] = f.x; vy[i] = f.y; }
  for (var i = 0; i < 5; i++) { for (var j = i + 1; j < 9; j++) { if (vx[j] < vx[i]) { let t = vx[i]; vx[i] = vx[j]; vx[j] = t; } if (vy[j] < vy[i]) { let t = vy[i]; vy[i] = vy[j]; vy[j] = t; } } }
  let start = vec2f(vx[4], vy[4]); var v = start; let dim = vec2f(textureDimensions(t0)); let s = p.src / dim; let c = (vec2f(q) + 0.5) * dim / vec2f(n); let h = 1.0 / dim;
  // The new picture's noise pulls the answer around. A slope only counts once it stands clear of that.
  let var0 = p.noise.x * p.noise.x * 0.25 + 1e-6; let damp = DAMP * var0; var slope = 0.0; var before = 0.0; var after = 0.0;
  var mine: array<f32, 81>; for (var i = 0; i < 81; i++) { mine[i] = textureSampleLevel(t0, samp, (c + vec2f(f32(i % 9 - 4), f32(i / 9 - 4)) * 1.4) * h, 0.0).x; }
  for (var it = 0; it < 3; it++) {
    var a = damp; var b = 0.0; var d = damp; var e = 0.0; var f = 0.0; var err = 0.0;
    for (var y = -4; y <= 4; y++) { for (var x = -4; x <= 4; x++) {
      let o = vec2f(f32(x), f32(y)); let u = (c + o * 1.4) * h; let w = u + v / p.src; let g = exp(-0.06 * dot(o, o)); let r = mine[(y + 4) * 9 + x + 4] - textureSampleLevel(t1, samp, w, 0.0).x; err += g * r * r;
      if (it == 2) { continue; }
      let gx = 0.5 * (textureSampleLevel(t1, samp, w + vec2f(h.x, 0.0), 0.0).x - textureSampleLevel(t1, samp, w - vec2f(h.x, 0.0), 0.0).x);
      let gy = 0.5 * (textureSampleLevel(t1, samp, w + vec2f(0.0, h.y), 0.0).x - textureSampleLevel(t1, samp, w - vec2f(0.0, h.y), 0.0).x);
      a += g * gx * gx; b += g * gx * gy; d += g * gy * gy; e += g * gx * r; f += g * gy * r;
    } }
    if (it < 2) { slope = (a * d - b * b) / (a + d); } if (it == 0) { before = err; } if (it == 2) { after = err; break; }
    let m = vec2f(d * e - b * f, a * f - b * e) / (a * d - b * b); v += clamp(m, vec2f(-1.0), vec2f(1.0)) * s;
  }
  if (all(start == vec2f(0.0))) { v *= smoothstep(G0, G1, (before - after) / var0); } else if (after > before) { v = start; }
  textureStore(o0, q, vec4f(v, at(t2, q).z, slope / (slope + SURE * var0) + 0.003));
}
// Smooth skin and walls cannot tell how they move. They follow the parts nearby that can.
@compute @workgroup_size(8, 8) fn follow(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let q = vec2i(id.xy); let c = at(t1, q).xyz; let me = at(t0, q); var s = vec4f(0.0); var w = 0.0; let soft = 1.0 / (p.noise.x * p.noise.x * 2.0 + 0.006);
  for (var y = -3; y <= 3; y++) { for (var x = -3; x <= 3; x++) { let k = q + vec2i(x, y) * i32(STEP); let f = at(t0, k); let e = at(t1, k).xyz - c; let g = f.w * exp(-0.12 * f32(x * x + y * y) - dot(e, e) * soft); s += g * f; w += g; } }
  textureStore(o0, q, vec4f(s.xy / w, me.z, max(me.w, s.w / w * 0.7)));
}

// Does the last picture, moved by this much, really look like the new one? Asked on a small copy, where noise is almost gone.
// t0 motion, t1 new, t2 last
@compute @workgroup_size(8, 8) fn verify(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let q = vec2i(id.xy); let f = at(t0, q); let uv = (vec2f(q) + 0.5) / vec2f(n) + f.xy / p.src; var m = vec3f(0.0); var sq = 0.0; var w = 0.0;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) { let o = vec2i(x, y); let d = at(t1, q + o).xyz - textureSampleLevel(t2, samp, uv + vec2f(o) / vec2f(n), 0.0).xyz; let g = exp(-0.35 * f32(x * x + y * y)); m += g * d; sq += d.x * d.x; w += g; } }
  m = abs(m / w); let fine = p.noise.x * 0.25 * K; let z = max(m.x / (fine * 0.45 + 0.002), max(m.y, m.z) / (p.noise.y * 0.25 * K * 0.45 + 0.004));
  let ok = (1.0 - smoothstep(1.5, 3.5, z)) * (1.0 - smoothstep(2.0, 5.0, sq / 25.0 / (fine * fine + 4e-6)));
  textureStore(o0, q, vec4f(f.xy, ok, f.w));
}

// ---- averaging over time ----
fn cubic(t: texture_2d<f32>, uv: vec2f) -> vec4f {
  let dim = vec2f(textureDimensions(t)); let x = uv * dim - 0.5; let f = fract(x); let b = floor(x) + 0.5;
  let w0 = f * (-0.5 + f * (1.0 - 0.5 * f)); let w1 = 1.0 + f * f * (-2.5 + 1.5 * f); let w2 = f * (0.5 + f * (2.0 - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
  let w = w1 + w2; let m = (b + w2 / w) / dim; let l = (b - 1.0) / dim; let h = (b + 2.0) / dim;
  var c = textureSampleLevel(t, samp, m, 0.0) * w.x * w.y + textureSampleLevel(t, samp, vec2f(l.x, m.y), 0.0) * w0.x * w.y + textureSampleLevel(t, samp, vec2f(h.x, m.y), 0.0) * w3.x * w.y
    + textureSampleLevel(t, samp, vec2f(m.x, l.y), 0.0) * w.x * w0.y + textureSampleLevel(t, samp, vec2f(m.x, h.y), 0.0) * w.x * w3.y;
  return c / (w.x * w.y + w0.x * w.y + w3.x * w.y + w.x * w0.y + w.x * w3.y);
}
const DAMP = 2.0;
const SURE = 12.0;
const K = 1.2;
const G0 = 0.0;
const G1 = 1.0;
const R0 = 2.0;
const R1 = 4.0;
// t0 new picture, t1 history (color, frames averaged), t2 motion
@compute @workgroup_size(8, 8) fn temporal(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.src)) { return; }
  let q = vec2i(id.xy); let c = at(t0, q).xyz; if (p.e.y > 0.5 || p.noise.w <= 1.0) { textureStore(o0, q, vec4f(c, 1.0)); return; }
  let uv = (vec2f(q) + 0.5) / p.src; let f = textureSampleLevel(t2, samp, uv, 0.0); let hv = uv + f.xy / p.src;
  if (any(hv < vec2f(0.0)) || any(hv > vec2f(1.0))) { textureStore(o0, q, vec4f(c, 1.0)); return; }
  let moving = any(abs(f.xy) > vec2f(0.02)); var h = select(vec4f(at(t1, q)), cubic(t1, hv), moving); let count = at(t1, vec2i(hv * p.src)).w;
  // The difference, averaged over a small patch: noise cancels out there, real change does not.
  var d = vec3f(0.0); var ws = 0.0; var m = vec3f(0.0); var s = vec3f(0.0); var sq = 0.0;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) { 
    let k = q + vec2i(x, y); let w = exp(-0.22 * f32(x * x + y * y)); let a = at(t0, k).xyz; let b = select(at(t1, k).xyz, textureSampleLevel(t1, samp, hv + vec2f(f32(x), f32(y)) / p.src, 0.0).xyz, moving);
    d += w * (a - b); sq += (a.x - b.x) * (a.x - b.x); m += w * a; s += w * a * a; ws += w; } }
  d /= ws; m /= ws; let dev = sqrt(max(s / ws - m * m, vec3f(0.0)));
  let n = p.noise.xyy; let quiet = n * 0.34 + 0.0025; let z = abs(d) / quiet; let off = max(z.x, 0.8 * max(z.y, z.z));
  // Texture that slid by a pixel cancels out in the average above, so its size is checked as well.
  let rough = sq / 25.0 / (p.noise.x * p.noise.x * (1.0 + 1.0 / max(count, 1.0)) + 6e-6);
  let trust = (1.0 - smoothstep(1.7, 4.0, off)) * (1.0 - smoothstep(R0, R1, rough));
  let box = 1.2 * dev + 1.5 * n * 0.4 + 0.002; let held = clamp(h.xyz, m - box, m + box);
  let frames = min(count * trust * f.z + 1.0, p.noise.w); textureStore(o0, q, vec4f(mix(held, c, 1.0 / frames), frames));
}

// ---- averaging over neighbours that look alike ----
const RING = array<vec2f, 24>(vec2f(1.0, 0.0), vec2f(-1.0, 0.0), vec2f(0.0, 1.0), vec2f(0.0, -1.0), vec2f(1.0, 1.0), vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(-1.0, -1.0), vec2f(2.0, 0.0), vec2f(-2.0, 0.0), vec2f(0.0, 2.0), vec2f(0.0, -2.0),
  vec2f(2.0, 1.0), vec2f(-2.0, -1.0), vec2f(-1.0, 2.0), vec2f(1.0, -2.0), vec2f(2.0, -1.0), vec2f(-2.0, 1.0), vec2f(1.0, 2.0), vec2f(-1.0, -2.0), vec2f(3.0, 0.0), vec2f(-3.0, 0.0), vec2f(0.0, 3.0), vec2f(0.0, -3.0));
fn soft3(q: vec2i) -> f32 { return 0.25 * at(t0, q).x + 0.125 * (at(t0, q + vec2i(1, 0)).x + at(t0, q - vec2i(1, 0)).x + at(t0, q + vec2i(0, 1)).x + at(t0, q - vec2i(0, 1)).x) + 0.0625 * (at(t0, q + vec2i(1, 1)).x + at(t0, q - vec2i(1, 1)).x + at(t0, q + vec2i(1, -1)).x + at(t0, q - vec2i(1, -1)).x); }
fn soft3c(q: vec2i) -> vec2f { return 0.25 * at(t0, q).yz + 0.1875 * (at(t0, q + vec2i(1, 0)).yz + at(t0, q - vec2i(1, 0)).yz + at(t0, q + vec2i(0, 1)).yz + at(t0, q - vec2i(0, 1)).yz); }
// Brightness of the pixel and of the ones left of it, above it and both.
fn four(q: vec2i) -> vec4f { return textureGather(0, t0, samp, vec2f(q) / p.src); }
const SY = 1.1;
const SC = 4.5;
// MODE 0: first pass, writes YCoCg. MODE 1: wider second pass, mostly for color, writes RGB.
@compute @workgroup_size(8, 8) fn spatial(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.src)) { return; }
  let q = vec2i(id.xy); let c = at(t0, q); var r = c.xyz;
  if (p.noise.z > 0.0) {
    // What is left after averaging over time decides how hard to look around. Whole patches are compared, not single
    // pixels, so weave and hair strands only mix with their own kind.
    let left = sqrt(1.0 / max(1.0, 2.0 * c.w - 1.0)); let sy0 = p.noise.x * left * select(1.0, 0.45, MODE == 1u); let sc0 = p.noise.y * left * select(1.0, 0.6, MODE == 1u);
    let hy = p.noise.z * SY * sy0 + 0.0006; let hc = p.noise.z * SC * sc0 + 0.003; let floor2 = 2.0 * sy0 * sy0;
    var sy = 0.0; var wy = 0.0; var top = 0.02; var sc = c.yz; var wc = 1.0; let kc = 1.0 / (2.0 * hc * hc); let cc = soft3c(q);
    let m0 = four(q); let m1 = four(q + vec2i(1, 0)); let m2 = four(q + vec2i(0, 1)); let m3 = four(q + 1);
    for (var i = 0; i < 24; i++) {
      let k = q + vec2i(RING[i] * STEP); let v = at(t0, k); let e0 = m0 - four(k); let e1 = m1 - four(k + vec2i(1, 0)); let e2 = m2 - four(k + vec2i(0, 1)); let e3 = m3 - four(k + 1); let d = (dot(e0 * e0, vec4f(0.5, 0.25, 0.5, 1.0)) + dot(e1 * e1, vec4f(0.25, 0.5, 1.0, 0.5)) + dot(e2 * e2, vec4f(1.0, 0.5, 0.25, 0.5)) + dot(e3 * e3, vec4f(0.5, 1.0, 0.5, 0.25))) / 9.0;
      let near = exp(-dot(RING[i], RING[i]) * 0.05); let a = near * exp(-max(d - floor2, 0.0) / (hy * hy)); sy += a * v.x; wy += a; top = max(top, a);
      let dc = v.yz - cc; let b = near * exp(-max(d - floor2, 0.0) / (16.0 * hy * hy + 0.0008) - dot(dc, dc) * kc); sc += b * v.yz; wc += b;
    }
    r = vec3f((sy + top * c.x) / (wy + top), sc / wc);
  }
  if (MODE == 1u) { textureStore(o0, q, vec4f(clamp(from_ycc(r), vec3f(0.0), vec3f(1.0)), 1.0)); } else { textureStore(o0, q, vec4f(r, c.w)); }
}

// ---- small numbers for the processor ----
// 64 by 36 tiles: mean color, difference from the last raw picture, local roughness.
@compute @workgroup_size(8, 8) fn stats(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= 64u || id.y >= 36u) { return; }
  let cell = p.src / vec2f(64.0, 36.0); let o = vec2f(id.xy) * cell; var c = vec3f(0.0); var dy = 0.0; var dc = 0.0; var hp = 0.0; 
  for (var y = 0; y < 8; y++) { for (var x = 0; x < 8; x++) {
    let q = vec2i(o + (vec2f(f32(x), f32(y)) + 0.5) / 8.0 * cell); let a = at(t0, q).xyz; let b = at(t1, q).xyz; c += a; dy += abs(a.x - b.x); dc += 0.5 * (abs(a.y - b.y) + abs(a.z - b.z));
    hp += abs(4.0 * a.x - 2.0 * (at(t0, q + vec2i(1, 0)).x + at(t0, q - vec2i(1, 0)).x + at(t0, q + vec2i(0, 1)).x + at(t0, q - vec2i(0, 1)).x) + at(t0, q + vec2i(1, 1)).x + at(t0, q - vec2i(1, 1)).x + at(t0, q + vec2i(1, -1)).x + at(t0, q - vec2i(1, -1)).x);
  } }
  let i = (id.y * 64u + id.x) * 6u; let r = from_ycc(c / 64.0); fbuf[i] = r.r; fbuf[i + 1u] = r.g; fbuf[i + 2u] = r.b; fbuf[i + 3u] = dy / 64.0; fbuf[i + 4u] = dc / 64.0; fbuf[i + 5u] = hp / 64.0;
}
// Three planes of a small picture, the way the models want it. MODE 0: -1 to 1. MODE 1: the photo statistics the depth model learned with.
@compute @workgroup_size(8, 8) fn small(@builtin(global_invocation_id) id: vec3u) {
  var w = 512u; var h = 288u; if (MODE == 1u) { w = 392u; h = 224u; } if (id.x >= w || id.y >= h) { return; }
  let n = vec2f(f32(w), f32(h)); let e = 0.25 / n; let uv = (vec2f(id.xy) + 0.5) / n;
  let c = 0.25 * (textureSampleLevel(t0, samp, uv + e, 0.0) + textureSampleLevel(t0, samp, uv - e, 0.0) + textureSampleLevel(t0, samp, uv + vec2f(e.x, -e.y), 0.0) + textureSampleLevel(t0, samp, uv + vec2f(-e.x, e.y), 0.0)).rgb;
  let v = select(c * 2.0 - 1.0, (c - vec3f(0.485, 0.456, 0.406)) / vec3f(0.229, 0.224, 0.225), MODE == 1u); let i = id.y * w + id.x; let m = w * h;
  fbuf[i] = v.r; fbuf[i + m] = v.g; fbuf[i + 2u * m] = v.b;
}

// ---- the person's outline ----
// t0 picture, t1 rough outline from the model. Snaps the outline to real edges in the picture.
@compute @workgroup_size(8, 8) fn outline(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n); let dim = vec2f(textureDimensions(t1)); let c = textureSampleLevel(t0, samp, uv, 0.0).rgb; let raw = textureSampleLevel(t1, samp, uv, 0.0).r;
  var lo = 1.0; var hi = 0.0; for (var i = 0; i < 8; i++) { let v = textureSampleLevel(t1, samp, uv + RING[i] * 1.5 / dim, 0.0).r; lo = min(lo, v); hi = max(hi, v); }
  var a = raw;
  if (hi - lo > 0.04) {
    var s = 0.0; var w = 0.0;
    for (var i = 0; i < 24; i++) { let u = uv + RING[i] * 1.1 / dim; let k = textureSampleLevel(t0, samp, u, 0.0).rgb - c; let g = exp(-dot(k, k) * 180.0 - dot(RING[i], RING[i]) * 0.06); s += g * textureSampleLevel(t1, samp, u, 0.0).r; w += g; }
    a = mix(raw, (s + raw * 0.6) / (w + 0.6), 0.85);
  }
  textureStore(o0, vec2i(id.xy), vec4f(a, a, a, 1.0));
}

// The outline from the last picture, moved to where the person is now. t0 outline, t1 motion back to the last picture
@compute @workgroup_size(8, 8) fn carry(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n); textureStore(o0, vec2i(id.xy), vec4f(textureSampleLevel(t0, samp, uv + textureSampleLevel(t1, samp, uv, 0.0).xy / p.src, 0.0).r, 0.0, 0.0, 1.0));
}

// ---- enlarging ----
// Follows edges: samples more along an edge than across it, so diagonals stay clean instead of turning into stairs.
fn place(id: vec2u) -> vec2f { var u = (vec2f(id) + 0.5) / p.out; if (p.e.x > 0.5) { u.x = 1.0 - u.x; } return p.view.xy + u * p.view.zw; }
// The face for the model that draws it: three planes of half floats, two pixels per run. view is where it is, a.x the looks across each pixel.
@compute @workgroup_size(8, 8) fn crop(@builtin(global_invocation_id) id: vec3u) {
  let w = u32(p.out.x); let h = u32(p.out.y); if (id.x * 2u >= w || id.y >= h) { return; } var c: array<vec3f, 2>; let n = i32(p.a.x);
  for (var i = 0u; i < 2u; i++) { for (var y = 0; y < n; y++) { for (var x = 0; x < n; x++) { let o = (vec2f(f32(x), f32(y)) - 0.5 * f32(n - 1)) / f32(n); c[i] += textureSampleLevel(t0, samp, p.view.xy + (vec2f(vec2u(id.x * 2u + i, id.y)) + 0.5 + o) / p.out * p.view.zw, 0.0).rgb; } } c[i] /= f32(n * n); }
  for (var k = 0u; k < 3u; k++) { buf[(k * h + id.y) * (w / 2u) + id.x] = pack2x16float(vec2f(c[0][k], c[1][k])); }
}
// How much of the redrawn face to show here. Fades towards its sides, but not where the picture itself ends.
fn faced(uv: vec2f) -> f32 {
  if (p.more.x <= 0.0) { return 0.0; } var e = (uv - p.face.xy) / p.face.zw * 2.0 - 1.0; if (any(abs(e) >= vec2f(1.0))) { return 0.0; }
  let ends = p.face.xy + p.face.zw; if (e.x < 0.0 && p.face.x < 1e-4 || e.x > 0.0 && ends.x > 0.9999) { e.x = 0.0; } if (e.y < 0.0 && p.face.y < 1e-4 || e.y > 0.0 && ends.y > 0.9999) { e.y = 0.0; }
  let d = e * e; return p.more.x * (1.0 - smoothstep(0.62, 0.97, sqrt(sqrt(dot(d, d)))));
}
fn redrawn(uv: vec2f) -> vec3f { // t1 holds the red, green and blue planes below each other.
  let n = vec2f(textureDimensions(t1)); let e = (uv - p.face.xy) / p.face.zw; let h = n.y / 3.0; let y = clamp(e.y * h, 0.5, h - 0.5); var c = vec3f(0.0); for (var k = 0; k < 3; k++) { c[k] = textureSampleLevel(t1, samp, vec2f(e.x, (y + f32(k) * h) / n.y), 0.0).r; } return c;
}
fn square(at: vec2f) -> mat3x4f { let uv = at / p.src; return mat3x4f(textureGather(0, t0, samp, uv), textureGather(1, t0, samp, uv), textureGather(2, t0, samp, uv)); }
fn luma4(c: mat3x4f) -> vec4f { return c * vec3f(0.2126, 0.7152, 0.0722); }
// How much each pixel of a square counts. Close to a Lanczos window, without its sines.
fn pull(o: vec2f, dir: vec2f, squash: vec2f) -> vec4f {
  let dx = o.x + vec4f(0.0, 1.0, 1.0, 0.0); let dy = o.y + vec4f(1.0, 1.0, 0.0, 0.0); let u = (dx * dir.x + dy * dir.y) * squash.x; let v = (dy * dir.x - dx * dir.y) * squash.y;
  let z = min(u * u + v * v, vec4f(4.0)); let r = sqrt(max(z, vec4f(1e-6))) * 3.14159265; return sin(r) * sin(0.5 * r) / (0.5 * r * r);
}
// t0 the clean picture, t1 the redrawn face, t2 motion back to the last picture, t3 the last clean picture. Leaves in the alpha how much of the face went in.
@compute @workgroup_size(8, 8) fn enlarge(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.out)) { return; }
  let uv = place(id.xy); let ratio = p.src * p.view.zw / p.out; var r = vec3f(0.0);
  // From a face drawn for the last picture mostly the added detail is used, because the face itself moved. It follows the motion since then, and stays out where that is unclear.
  let old = p.more.y > 0.5; var there = uv; var sure = 1.0; if (old && p.more.x > 0.0) { let m = textureSampleLevel(t2, samp, uv, 0.0); there += m.xy / p.src; sure = m.z; } let face = faced(there) * sure;
  if (face >= 1.0 && !old) { textureStore(o0, vec2i(id.xy), vec4f(clamp(redrawn(uv), vec3f(0.0), vec3f(1.0)), 1.0)); return; }
  if (ratio.x > 1.3) { for (var y = 0; y < 3; y++) { for (var x = 0; x < 3; x++) { r += textureSampleLevel(t0, samp, uv + (vec2f(f32(x), f32(y)) - 1.0) / 3.0 * p.view.zw / p.out, 0.0).rgb; } } r /= 9.0; }
  else {
    // Where the two sizes match there is nothing to work out.
    let x = uv * p.src - 0.5; let near = round(x); if (all(abs(x - near) < vec2f(1e-3)) && face <= 0.0) { textureStore(o0, vec2i(id.xy), vec4f(clamp(at(t0, vec2i(near)).rgb, vec3f(0.0), vec3f(1.0)), 0.0)); return; }
    // The 16 pixels around, read as four squares of 2 by 2: left or right (0, 1), upper or lower. Within a square the order is lower left, lower right, upper right, upper left.
    let f = fract(x); let b = floor(x); let c00 = square(b); let c10 = square(b + vec2f(2.0, 0.0)); let c01 = square(b + vec2f(0.0, 2.0)); let c11 = square(b + vec2f(2.0, 2.0));
    let l00 = luma4(c00); let l10 = luma4(c10); let l01 = luma4(c01); let l11 = luma4(c11);
    let gx = vec4f(l10.xy - l00.xy, l11.wz - l01.wz); let gy = vec4f(l01.z - l00.z, l11.w - l10.w, l01.y - l00.y, l11.x - l10.x);
    let at4 = vec4f((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y); let j = vec3f(dot(at4, gx * gx), dot(at4, gy * gy), dot(at4, gx * gy));
    let disc = sqrt((j.x - j.y) * (j.x - j.y) + 4.0 * j.z * j.z); let big = 0.5 * (j.x + j.y + disc); let coh = disc / (j.x + j.y + 0.0006);
    let turn = clamp((j.x - j.y) / max(disc, 1e-9), -1.0, 1.0); let dir = vec2f(sqrt(0.5 + 0.5 * turn), select(-1.0, 1.0, j.z >= 0.0) * sqrt(0.5 - 0.5 * turn)); let st = coh * coh * smoothstep(0.0004, 0.006, big); let squash = vec2f(1.0 + 0.2 * st, 1.0 - 0.45 * st);
    let w00 = pull(vec2f(-1.0, -1.0) - f, dir, squash); let w10 = pull(vec2f(1.0, -1.0) - f, dir, squash); let w01 = pull(vec2f(-1.0, 1.0) - f, dir, squash); let w11 = pull(vec2f(1.0, 1.0) - f, dir, squash);
    r = w00 * c00 + w10 * c10 + w01 * c01 + w11 * c11; let w = dot(w00 + w10 + w01 + w11, vec4f(1.0));
    let n0 = vec3f(c00[0].y, c00[1].y, c00[2].y); let n1 = vec3f(c10[0].x, c10[1].x, c10[2].x); let n2 = vec3f(c01[0].z, c01[1].z, c01[2].z); let n3 = vec3f(c11[0].w, c11[1].w, c11[2].w); let lo = min(min(n0, n1), min(n2, n3)); let hi = max(max(n0, n1), max(n2, n3));
    r = r / w; let t = 0.15 * (hi - lo); r = clamp(r, lo - t, hi + t);
  }
  if (face > 0.0) { if (old) { r = mix(r, redrawn(there) + 0.7 * (r - cubic(t3, there).rgb), face); } else { r = mix(r, redrawn(uv), face); } }
  textureStore(o0, vec2i(id.xy), vec4f(clamp(r, vec3f(0.0), vec3f(1.0)), face));
}
fn skin(c: vec3f) -> f32 { // How much a color looks like skin of any shade: a narrow hue, whatever the brightness.
  let y = to_ycc(c); let m = length(y.yz) / max(y.x, 0.05); let hue = atan2(y.z, y.y); return smoothstep(0.06, 0.16, m) * (1.0 - smoothstep(0.62, 0.85, m)) * (1.0 - smoothstep(0.28, 0.62, abs(hue + 0.12))); }
fn blurred(uv: vec2f, r: f32) -> vec3f { var s = textureSampleLevel(t0, samp, uv, 0.0).rgb; var w = 1.0; for (var i = 0; i < 12; i++) { let g = exp(-dot(RING[i], RING[i]) * 0.3); s += g * textureSampleLevel(t0, samp, uv + RING[i] * r / p.out, 0.0).rgb; w += g; } return s / w; }
// t0 enlarged picture, t1 outline
@compute @workgroup_size(8, 8) fn detail(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.out)) { return; }
  let q = vec2i(id.xy); let uv = (vec2f(q) + 0.5) / p.out; let c = at(t0, q).rgb; let k = max(1.0, p.out.y / (p.src.y * p.view.w)); 
  let s1 = blurred(uv, 0.75 * k); let s2 = blurred(uv, 2.6 * k); let y = luma(c); let y1 = luma(s1); let y2 = luma(s2); let d1 = y - y1; let d2 = y1 - y2;
  let person = select(1.0, textureSampleLevel(t1, samp, place(id.xy), 0.0).r, p.d.y > 0.5); let sk = skin(s2) * person; let core = 0.35 * p.noise.x / sqrt(max(1.0, p.noise.w * 0.5)) + 0.0025;
  // Ignore differences the size of the leftover noise, boost the middle ones, leave hard edges that are already sharp.
  let g1 = d1 * smoothstep(0.3 * core, 2.0 * core, abs(d1)); let g2 = d2 * smoothstep(0.3 * core, 2.5 * core, abs(d2)); let edge = 1.0 / (1.0 + 9.0 * abs(d2)); let calm = 1.0 - 0.55 * sk * min(1.0, p.a.w * 1.6);
  var add = p.a.y * (2.6 * p.a.z * g1 * edge * calm + 0.95 * g2 * edge * (1.0 - 0.7 * sk));
  add = clamp(add, -0.09, 0.09); var r = c + add;
  // Skin: soften blotches of a few pixels, keep both the finest texture and the shape of the face.
  if (p.a.w > 0.0) { let s3 = blurred(uv, 5.0 * k); let b2 = s2 - s3; let m = 1.0 - smoothstep(0.015, 0.06, abs(luma(b2))); let even = r - p.a.w * sk * m * (0.75 * b2 + 0.45 * vec3f(d2)); r = even; }
  textureStore(o0, q, vec4f(clamp(r, vec3f(0.0), vec3f(1.0)), 1.0));
}

// ---- the lens ----
// Half size: linear color of the scene behind the person, and how far out of focus each spot is.
@compute @workgroup_size(8, 8) fn behind(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n); let src = place(vec2u(uv * p.out)); let e = 0.5 / p.out;
  let c = lin(0.25 * (textureSampleLevel(t0, samp, uv + e, 0.0) + textureSampleLevel(t0, samp, uv - e, 0.0) + textureSampleLevel(t0, samp, uv + vec2f(e.x, -e.y), 0.0) + textureSampleLevel(t0, samp, uv + vec2f(-e.x, e.y), 0.0)).rgb);
  let m = select(0.0, textureSampleLevel(t1, samp, src, 0.0).r, p.d.y > 0.5); var far = 1.0;
  if (p.d.z > 0.5) { let d = textureSampleLevel(t2, samp, src, 0.0).r; let gap = abs(p.d.x - d) / max(p.d.x, 0.15); far = mix(1.0, clamp(gap * 1.5, 0.12, 1.15), p.b.z); }
  textureStore(o0, vec2i(id.xy), vec4f(c, far * (1.0 - smoothstep(0.35, 0.75, m))));
}
// Gathers light over a disc, like an open aperture. Bright spots weigh more, which turns lamps into discs.
@compute @workgroup_size(8, 8) fn bokeh(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n); let here = textureLoad(t0, vec2i(id.xy), 0); let big = p.b.x * 0.5; let turn = hash(vec3f(vec2f(id.xy), 1.0)) * 0.6; 
  var s = vec3f(0.0); var w = 0.0; let mine = select(here.a, 1.0, here.a < 0.02) * big; const N = 64;
  for (var i = 0; i < N; i++) {
    let r = sqrt((f32(i) + 0.5) / f32(N)); let a = f32(i) * 2.39996323 + turn; let o = vec2f(cos(a), sin(a)) * r * big; let v = textureSampleLevel(t0, samp, uv + o / vec2f(n), 0.0);
    let reach = max(v.a * big, 0.6); let l = luma(v.rgb); let fits = smoothstep(-1.0, 1.0, max(min(reach, mine), 0.8) - r * big); let k = fits * smoothstep(0.0, 0.12, v.a) * (1.0 + p.b.y * 10.0 * smoothstep(0.55, 1.0, l)); s += k * v.rgb; w += k;
  }
  let own = select(0.0, 0.05, here.a > 0.1); s += own * here.rgb; w += own;
  textureStore(o0, vec2i(id.xy), vec4f(select(here.rgb, s / max(w, 1e-4), w > 1e-3), min(1.0, w)));
}
@compute @workgroup_size(8, 8) fn settle(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n); var s = vec4f(0.0); var w = 0.0; let r = max(0.8, p.b.x * 0.05);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) { let v = textureSampleLevel(t0, samp, uv + vec2f(f32(x), f32(y)) * r / vec2f(n), 0.0); let k = max(v.a, 0.001) * (2.0 - f32(abs(x))) * (2.0 - f32(abs(y))); s += k * v; w += k; } }
  textureStore(o0, vec2i(id.xy), s / w);
}
// A wide soft copy for bloom. STEP 0 picks the bright parts, otherwise it spreads them.
@compute @workgroup_size(8, 8) fn bloom(@builtin(global_invocation_id) id: vec3u) {
  let n = textureDimensions(o0); if (any(id.xy >= n)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / vec2f(n);
  if (MODE == 0u) { let c = lin(textureSampleLevel(t0, samp, uv, 0.0).rgb); let l = luma(c); textureStore(o0, vec2i(id.xy), vec4f(c * smoothstep(0.45, 1.0, l), 1.0)); return; }
  var s = vec3f(0.0); var w = 0.0; for (var i = 0; i < 24; i++) { let g = exp(-dot(RING[i], RING[i]) * 0.2); s += g * textureSampleLevel(t0, samp, uv + RING[i] * STEP / vec2f(n), 0.0).rgb; w += g; } textureStore(o0, vec2i(id.xy), vec4f(s / w, 1.0));
}

// ---- color ----
fn curve(x: f32, k: f32) -> f32 { // Contrast around middle gray with soft ends, so nothing slams into white or black.
  let v = clamp(x, 0.0, 1.0); let s = v * v * (3.0 - 2.0 * v); let q = select(1.0 - 2.0 * (1.0 - v) * (1.0 - v), 2.0 * v * v, v < 0.5); return mix(v, mix(s, q, 0.35), k); }
fn grade(c0: vec3f, person: f32, uv: vec2f, q: vec2f) -> vec3f {
  var c = c0 * p.gain.rgb; let room = 1.0 - person; 
  c *= mix(1.0, p.c.x, room); let l0 = luma(c);
  // Light on the face: lifts shadows and middle tones, leaves highlights, like a soft lamp behind the camera.
  let g = 1.0 + p.c.z * person * (1.0 - smoothstep(0.18, 0.75, l0)); c *= g;
  let l = luma(c); c = mix(vec3f(l), c, 1.0 + (p.c.y) * room);
  let over = max(max(c.r, c.g), c.b); if (over > 0.8) { let t = 0.8 + 0.2 * (1.0 - exp(-(over - 0.8) / 0.2)); c = mix(c * t / over, vec3f(t), smoothstep(1.0, 3.0, over) * 0.6); }
  var e = gam(c); let y = luma(e); let k = p.gain.w; let yc = curve(y, k); let per = vec3f(curve(e.r, k), curve(e.g, k), curve(e.b, k)); e = mix(e * yc / max(y, 1e-3), per, 0.6);
  let y2 = luma(e); let sat = max(max(e.r, e.g), e.b) - min(min(e.r, e.g), e.b); let sk = skin(e) * person;
  e = mix(vec3f(y2), e, p.high.w * (1.0 + p.c.w * (1.0 - smoothstep(0.2, 0.8, sat)) * (1.0 - 0.5 * sk)));
  let dark = (1.0 - y2) * (1.0 - y2); e += p.shadow.rgb * dark * 2.0 + p.high.rgb * y2 * (1.0 - 0.3 * y2); e = e * (1.0 - p.shadow.w) + p.shadow.w;
  let v = (uv - 0.5) * vec2f(1.0, 0.8); e *= 1.0 - p.lens.y * smoothstep(0.15, 0.75, length(v)) * 0.75;
  if (p.lens.z > 0.0) { let n = hash(vec3f(q, p.lens.w)) + hash(vec3f(q + 0.5, p.lens.w + 7.0)) - 1.0; e += n * p.lens.z * 0.09 * (1.0 - y2) * (0.35 + y2); }
  return clamp(e, vec3f(0.0), vec3f(1.0));
}
// t0 sharp picture, t1 outline, t2 blurred room, t3 bloom
@compute @workgroup_size(8, 8) fn finish(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.out)) { return; }
  let q = vec2i(id.xy); let uv = (vec2f(q) + 0.5) / p.out; let c = lin(at(t0, q).rgb); let m = select(1.0, textureSampleLevel(t1, samp, place(id.xy), 0.0).r, p.d.y > 0.5);
  let soft = mix(0.42, 0.18, p.b.w); let a = smoothstep(0.5 - soft, 0.5 + soft, m); var r = c;
  if (p.b.x > 0.5) {
    let far = textureSampleLevel(t2, samp, uv, 0.0).rgb;
    // At a half-covered hair the camera saw hair plus old background. Take that background out before putting in the new one.
    let near = c; let hair = clamp((c - (1.0 - a) * far) / max(a, 0.25), min(c, far) * 0.3, max(c, vec3f(0.02)) * 1.3); r = mix(far, mix(hair, near, smoothstep(0.6, 1.0, a)), a);
  }
  r += textureSampleLevel(t3, samp, uv, 0.0).rgb * p.lens.x;
  textureStore(o0, q, vec4f(mix(at(t0, q).rgb, grade(r, select(1.0, a, p.d.y > 0.5), uv, vec2f(q)), p.e.w), 1.0));
}

// ---- in-between pictures ----
// t0 this picture, t1 the last one, t2 motion from this one back to the last. Makes the moment halfway between.
@compute @workgroup_size(8, 8) fn between(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.out)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / p.out; let k = vec2f(select(1.0, -1.0, p.e.x > 0.5), 1.0) / (p.src * p.view.zw); 
  var y = uv; var f = vec2f(0.0); for (var i = 0; i < 4; i++) { f = textureSampleLevel(t2, samp, place(vec2u(clamp(y, vec2f(0.0), vec2f(0.9999)) * p.out)), 0.0).xy * k; y = uv - 0.5 * f; }
  let a = textureSampleLevel(t0, samp, y, 0.0).rgb; let b = textureSampleLevel(t1, samp, y + f, 0.0).rgb; let d = length(a - b); 
  // Where the two do not agree something was uncovered. The new picture is the safer guess there.
  let plain = textureSampleLevel(t0, samp, uv, 0.0).rgb; let bad = smoothstep(0.10, 0.28, d); textureStore(o0, vec2i(id.xy), vec4f(mix(0.5 * (a + b), mix(a, plain, 0.5), bad), 1.0));
}

// ---- other programs ----
// t0 the picture, t1 what lies on top, its color already multiplied by its opacity. view is where it goes, a.x how many looks across each pixel needs.
@compute @workgroup_size(8, 8) fn paint(@builtin(global_invocation_id) id: vec3u) {
  if (any(vec2f(id.xy) >= p.out)) { return; }
  let q = vec2i(id.xy); var c = clamp(at(t0, q).rgb, vec3f(0.0), vec3f(1.0)); let uv = ((vec2f(q) + 0.5) / p.out - p.view.xy) / p.view.zw;
  if (all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0))) {
    let n = i32(p.a.x); let d = 1.0 / (p.out * p.view.zw * f32(n)); var s = vec4f(0.0);
    for (var y = 0; y < n; y++) { for (var x = 0; x < n; x++) { s += textureSampleLevel(t1, samp, uv + (vec2f(f32(x), f32(y)) - 0.5 * f32(n - 1)) * d, 0.0); } }
    s *= p.e.w / f32(n * n); c = c * (1.0 - s.a) + s.rgb;
  }
  textureStore(o0, q, vec4f(c, 1.0));
}
// Three bytes a pixel, four pixels per run. t1 is the camera itself, for programs that want it untouched. a.x is the looks across each pixel, a.y puts blue first.
@compute @workgroup_size(8, 8) fn rgb24(@builtin(global_invocation_id) id: vec3u) {
  let w = u32(p.out.x); if (id.x * 4u >= w || id.y >= u32(p.out.y)) { return; }
  var b: array<u32, 12>;
  for (var i = 0u; i < 4u; i++) { let q = vec2u(id.x * 4u + i, id.y); let n = i32(p.a.x); var c = vec3f(0.0);
    for (var y = 0; y < n; y++) { for (var x = 0; x < n; x++) { let o = (vec2f(f32(x), f32(y)) - 0.5 * f32(n - 1)) / f32(n) / p.out;
      if (p.d.w > 0.5) { c += clamp(from_ycc(textureSampleLevel(t1, samp, place(q) + o * p.view.zw, 0.0).xyz), vec3f(0.0), vec3f(1.0)); } else { c += shown((vec2f(q) + 0.5) / p.out + o); } } }
    c /= f32(n * n);
    if (p.a.y > 0.5) { c = c.bgr; } b[i * 3u] = byte(c.r * 255.0); b[i * 3u + 1u] = byte(c.g * 255.0); b[i * 3u + 2u] = byte(c.b * 255.0); }
  let at0 = (id.y * (w / 4u) + id.x) * 3u; for (var k = 0u; k < 3u; k++) { buf[at0 + k] = b[k * 4u] | b[k * 4u + 1u] << 8u | b[k * 4u + 2u] << 16u | b[k * 4u + 3u] << 24u; }
}

// ---- handing it over ----
fn shown(uv: vec2f) -> vec3f { return clamp(textureSampleLevel(t0, samp, uv, 0.0).rgb, vec3f(0.0), vec3f(1.0)); }
fn y709(c: vec3f) -> f32 { return 16.0 + 219.0 * luma(c); }
fn uv709(c: vec3f) -> vec2f { let y = luma(c); return vec2f(128.0) + 224.0 * vec2f((c.b - y) / 1.8556, (c.r - y) / 1.5748); }
fn byte(v: f32) -> u32 { return u32(clamp(v + 0.5, 0.0, 255.0)); }
// NV12, four pixels wide per run. p.out here is the size the other app asked for.
@compute @workgroup_size(8, 8) fn nv12(@builtin(global_invocation_id) id: vec3u) {
  let w = u32(p.out.x); let h = u32(p.out.y); if (id.x * 4u >= w || id.y >= h) { return; }
  var v = 0u; for (var i = 0u; i < 4u; i++) { v |= byte(y709(shown((vec2f(f32(id.x * 4u + i), f32(id.y)) + 0.5) / p.out))) << (8u * i); } buf[(id.y * w) / 4u + id.x] = v;
  if ((id.y & 1u) == 0u) { var c = 0u; for (var i = 0u; i < 2u; i++) { let k = uv709(shown((vec2f(f32(id.x * 4u + i * 2u), f32(id.y)) + 1.0) / p.out)); c |= (byte(k.x) | byte(k.y) << 8u) << (16u * i); } buf[(w * h) / 4u + (id.y / 2u * w) / 4u + id.x] = c; }
}
@compute @workgroup_size(8, 8) fn yuy2(@builtin(global_invocation_id) id: vec3u) {
  let w = u32(p.out.x); if (id.x * 2u >= w || id.y >= u32(p.out.y)) { return; }
  let a = shown((vec2f(f32(id.x * 2u), f32(id.y)) + 0.5) / p.out); let b = shown((vec2f(f32(id.x * 2u + 1u), f32(id.y)) + 0.5) / p.out); let c = uv709(0.5 * (a + b)); buf[id.y * (w / 2u) + id.x] = byte(y709(a)) | byte(c.x) << 8u | byte(y709(b)) << 16u | byte(c.y) << 24u;
}
// For the window. t0 finished, t1 as the camera sent it; left of the wipe shows the camera.
@compute @workgroup_size(8, 8) fn preview(@builtin(global_invocation_id) id: vec3u) {
  let w = u32(p.out.x); if (id.x >= w || id.y >= u32(p.out.y)) { return; }
  let uv = (vec2f(id.xy) + 0.5) / p.out; var c = shown(uv); if (uv.x < p.d.w) { c = clamp(from_ycc(textureSampleLevel(t1, samp, place(id.xy), 0.0).xyz), vec3f(0.0), vec3f(1.0)); }
  buf[id.y * w + id.x] = byte(c.r * 255.0) | byte(c.g * 255.0) << 8u | byte(c.b * 255.0) << 16u | 0xFF000000u;
}
