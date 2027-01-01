<script lang="ts">
  import { HIGH, LOW, begin, eqCurve, fOf, xOf } from './draw';
  import { byId } from './schema';
  import { hush } from './state.svelte';
  let { id }: { id: string } = $props();
  let canvas = $state<HTMLCanvasElement>()!; let box = $state<HTMLDivElement>()!; let w = $state(340); const h = $derived(Math.round(Math.min(280, Math.max(190, w * 0.42))));
  const centers = [100, 160, 250, 400, 630, 1000, 1600, 2500, 4000, 6300, 10000];
  const bands = [['low', 'Bass'], ['mud', 'Low mids'], ['mid', 'Mids'], ['presence', 'Presence'], ['air', 'Air']] as const;
  const isEq = $derived(id === 'eq');
  const gy = (g: number) => h / 2 - (g / 18) * (h / 2 - 8);
  const level = (db: number) => Math.min(h, Math.max(0, h - ((db + 95) / 90) * h));

  $effect(() => {
    const f = hush.frame, s = hush.sound; if (!canvas || !w) return;
    const { g, p } = begin(canvas);
    g.strokeStyle = p.line; g.lineWidth = 1; g.beginPath();
    for (const x of [100, 300, 1000, 3000, 10000]) { const px = Math.round(xOf(x, w)) + 0.5; g.moveTo(px, 0); g.lineTo(px, h); }
    if (isEq || id === 'autoTone') { g.moveTo(0, Math.round(h / 2) + 0.5); g.lineTo(w, Math.round(h / 2) + 0.5); }
    g.stroke();
    const line = (v: number[]) => { g.beginPath(); v.forEach((d, i) => { const x = (i / (v.length - 1)) * w; i ? g.lineTo(x, level(d)) : g.moveTo(x, level(d)); }); };
    if (f) {
      line(f.read.before); g.lineTo(w, h); g.lineTo(0, h); g.fillStyle = p.noise; g.globalAlpha = isEq ? 0.35 : 0.75; g.fill(); g.globalAlpha = 1;
      line(f.read.after); g.strokeStyle = p.voice; g.lineWidth = 2; g.lineJoin = 'round'; g.globalAlpha = isEq || id === 'autoTone' ? 0.55 : 1; g.stroke(); g.globalAlpha = 1;
    }
    g.strokeStyle = p.ink; g.lineWidth = 2;
    if (isEq) { g.beginPath(); for (let x = 0; x <= w; x += 2) { const y = gy(eqCurve(s.eq as any, fOf(x, w))); x ? g.lineTo(x, y) : g.moveTo(x, y); } g.globalAlpha = s.eq.on ? 1 : 0.4; g.stroke(); g.globalAlpha = 1; }
    if (id === 'autoTone' && f) { g.beginPath(); f.read.curve.forEach((v, i) => { const x = xOf(centers[i], w), y = gy(v); if (!i) g.moveTo(0, y); g.lineTo(x, y); }); g.lineTo(w, gy(f.read.curve[10])); g.stroke(); }
    const shade = (a: number, b: number) => { g.fillStyle = p.ink; g.globalAlpha = 0.1; g.fillRect(a, 0, b - a, h); g.globalAlpha = 1; };
    if (id === 'rumble') { const x = Math.max(2, xOf(s.rumble.freq, w)); shade(0, x); g.beginPath(); g.moveTo(x, 0); g.lineTo(x, h); g.stroke(); }
    if (id === 'detail') { const x = xOf(s.detail.freq, w); shade(x, w); g.beginPath(); g.moveTo(x, 0); g.lineTo(x, h); g.stroke(); }
    if (id === 'hum' && f && f.read.hum > 0) { g.beginPath(); for (let i = 1; i <= s.hum.harmonics; i++) { const x = xOf(f.read.hum * i, w); if (x < 0) continue; g.moveTo(x, 0); g.lineTo(x, 12); } g.stroke(); }
  });

  let held = $state('');
  const clamp = (v: number, a: number, b: number) => Math.min(b, Math.max(a, v));
  function limits(b: string) { const f = byId.eq.params.find((p) => p.key === `${b}Freq`) as any; return [f.min, f.max]; }
  function drag(e: PointerEvent) {
    if (!held) return; const r = box.getBoundingClientRect(); const [a, b] = limits(held);
    hush.edit('eq', `${held}Freq`, Math.round(clamp(fOf(e.clientX - r.left, w), a, b)));
    hush.edit('eq', `${held}Gain`, clamp(Math.round(((h / 2 - (e.clientY - r.top)) / (h / 2 - 8)) * 36) / 2, -15, 15));
  }
  function wheel(e: WheelEvent, b: string) { if (b === 'low' || b === 'air') return; e.preventDefault(); hush.edit('eq', `${b}Width`, clamp(+(hush.sound.eq[`${b}Width`] * (e.deltaY < 0 ? 1.12 : 0.89)).toFixed(2), 0.3, 6)); }
  function key(e: KeyboardEvent, b: string) {
    const [a, z] = limits(b), q = hush.sound.eq;
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') hush.edit('eq', `${b}Gain`, clamp(q[`${b}Gain`] + (e.key === 'ArrowUp' ? 0.5 : -0.5), -15, 15));
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') hush.edit('eq', `${b}Freq`, Math.round(clamp(q[`${b}Freq`] * (e.key === 'ArrowRight' ? 1.04 : 0.96), a, z)));
    else return; e.preventDefault();
  }
</script>
<figure>
  <div class="plot" bind:this={box} bind:clientWidth={w} style="height:{h}px">
    <canvas bind:this={canvas} aria-hidden="true"></canvas>
    {#if isEq}{#each bands as [b, name] (b)}
      <button class={{ held: held === b, dim: !hush.sound.eq.on }} type="button" style="left:{clamp(xOf(hush.sound.eq[`${b}Freq`], w), 9, w - 9)}px;top:{gy(hush.sound.eq[`${b}Gain`])}px"
        aria-label="{name}: {hush.sound.eq[`${b}Gain`]} dB at {hush.sound.eq[`${b}Freq`]} Hz. Arrow keys move it." title="{name}. Drag to shape, scroll to narrow, double-click to reset."
        onpointerdown={(e) => { held = b; e.currentTarget.setPointerCapture(e.pointerId); }} onpointermove={drag} onpointerup={() => (held = '')} onpointercancel={() => (held = '')}
        ondblclick={() => hush.edit('eq', `${b}Gain`, 0)} onwheel={(e) => wheel(e, b)} onkeydown={(e) => key(e, b)}></button>
    {/each}{/if}
  </div>
  <div class="axis" aria-hidden="true">{#each [[100, '100'], [300, '300'], [1000, '1 kHz'], [3000, '3'], [10000, '10']] as const as [f, t] (f)}<span style="left:{(Math.log(f / LOW) / Math.log(HIGH / LOW)) * 100}%">{t}</span>{/each}</div>
  <figcaption><span class="k raw"></span>{hush.page === 'files' ? 'Original' : 'Your mic'} <span class="k clean"></span>Cleaned {#if isEq}<span class="k ink"></span>Your curve{:else if id === 'autoTone'}<span class="k ink"></span>Correction{/if}</figcaption>
</figure>
<style>
  figure { margin: 0; }
  .plot { position: relative; border-radius: 8px; background: var(--well); overflow: hidden; }
  canvas { width: 100%; height: 100%; display: block; }
  button { position: absolute; width: 18px; height: 18px; margin: -9px; padding: 0; border: 3px solid var(--well); border-radius: 9px; background: var(--ink); cursor: grab; touch-action: none; }
  button::after { content: ''; position: absolute; inset: -9px; }
  button:hover, .held { background: var(--voice); } .held { cursor: grabbing; } .dim { background: var(--faint); }
  .axis { position: relative; height: 18px; margin-top: 4px; color: var(--faint); font-size: 12px; } .axis span { position: absolute; transform: translateX(-50%); }
  figcaption { display: flex; align-items: center; gap: 6px; margin-top: 4px; color: var(--soft); font-size: 13px; }
  .k { width: 12px; height: 4px; border-radius: 2px; } .k:not(:first-child) { margin-left: 10px; }
  .raw { background: var(--noise); } .clean { background: var(--voice); } .ink { background: var(--ink); }
</style>
