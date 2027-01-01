/** The colors around a canvas depend on the theme and on whether it sits on orange or on blue. Reread only when the theme changes. */
let colors = new WeakMap<Element, Record<string, string>>();
export const repaint = () => { colors = new WeakMap(); };
function palette(at: Element) {
  let p = colors.get(at); if (!p) { const c = getComputedStyle(at); colors.set(at, (p = Object.fromEntries(['ink', 'soft', 'faint', 'line', 'track', 'voice', 'noise', 'bad', 'fill', 'pick'].map((k) => [k, c.getPropertyValue(`--${k}`).trim()])))); }
  return p;
}
/** Clears the canvas at full screen resolution and returns it in CSS pixels. */
export function begin(c: HTMLCanvasElement) {
  const r = devicePixelRatio || 1, w = c.clientWidth, h = c.clientHeight;
  if (c.width !== Math.round(w * r) || c.height !== Math.round(h * r)) { c.width = Math.round(w * r); c.height = Math.round(h * r); }
  const g = c.getContext('2d')!; g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, w, h);
  return { g, w, h, p: palette(c) };
}
export const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
export const LOW = 60, HIGH = 18000;
export const xOf = (f: number, w: number) => (Math.log(f / LOW) / Math.log(HIGH / LOW)) * w;
export const fOf = (x: number, w: number) => LOW * Math.pow(HIGH / LOW, x / w);

type Eq = Record<string, number>;
/** Same filter math as the engine (tone.rs, dsp.rs), so the drawn curve is the real one. */
export function eqCurve(e: Eq, f: number) {
  const SR = 48000; let total = 0;
  const add = (b0: number, b1: number, b2: number, a0: number, a1: number, a2: number) => {
    const w = (2 * Math.PI * f) / SR, c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2 * w), s2 = Math.sin(2 * w);
    total += 10 * Math.log10(((b0 + b1 * c1 + b2 * c2) ** 2 + (b1 * s1 + b2 * s2) ** 2) / ((a0 + a1 * c1 + a2 * c2) ** 2 + (a1 * s1 + a2 * s2) ** 2));
  };
  const peak = (fq: number, q: number, gain: number) => { if (!gain) return; const w = (2 * Math.PI * fq) / SR, c = Math.cos(w), a = Math.sin(w) / (2 * q), g = 10 ** (gain / 40); add(1 + a * g, -2 * c, 1 - a * g, 1 + a / g, -2 * c, 1 - a / g); };
  const shelf = (fq: number, gain: number, high: boolean) => {
    if (!gain) return; const w = (2 * Math.PI * fq) / SR, al = Math.sin(w) / 1.414, a = 10 ** (gain / 40), s = 2 * Math.sqrt(a) * al, c = high ? -Math.cos(w) : Math.cos(w), k = high ? -1 : 1;
    add(a * (a + 1 - (a - 1) * c + s), k * 2 * a * (a - 1 - (a + 1) * c), a * (a + 1 - (a - 1) * c - s), a + 1 + (a - 1) * c + s, k * -2 * (a - 1 + (a + 1) * c), a + 1 + (a - 1) * c - s);
  };
  shelf(e.lowFreq, e.lowGain, false); peak(e.mudFreq, e.mudWidth, e.mudGain); peak(e.midFreq, e.midWidth, e.midGain); peak(e.presenceFreq, e.presenceWidth, e.presenceGain); shelf(e.airFreq, e.airGain, true);
  return total;
}
