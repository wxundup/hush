<script lang="ts">
  import { begin } from './draw'; import { hush } from './state.svelte';
  let canvas = $state<HTMLCanvasElement>()!, w = $state(0), h = $state(0);
  const STEP = 8, height = (v: number) => Math.pow(Math.max(0, ((v > 1e-5 ? 20 * Math.log10(v) : -100) + 62) / 62), 1.35);
  // What the mic picks up, and in front of it what goes out. The blue that stays visible is what Hush took away.
  $effect(() => {
    hush.frame; hush.prefs.theme; if (!canvas || !w || !h) return; const { g, p } = begin(canvas), mid = h / 2, n = Math.ceil(w / STEP) + 1, first = hush.total - hush.steps.length, last = Math.floor(hush.total / STEP), slip = hush.total % STEP;
    g.strokeStyle = p.line; g.lineWidth = 1; g.beginPath(); for (const db of [-12, -36]) for (const s of [-1, 1]) { const y = Math.round(mid + s * height(10 ** (db / 20)) * (mid - 10)) + 0.5; g.moveTo(0, y); g.lineTo(w, y); } g.stroke();
    const bars = (k: 0 | 1, color: string, wide: number) => {
      g.strokeStyle = color; g.lineWidth = wide; g.lineCap = 'round'; g.beginPath();
      for (let i = 0; i < n; i++) { const at = (last - i) * STEP - first; let m = 0; for (let j = at; j < at + STEP; j++) if (hush.steps[j]) m = Math.max(m, hush.steps[j][k]); const y = Math.max(0.5, height(m) * (mid - 10)), x = w + STEP / 2 - i * STEP - slip; g.moveTo(x, mid - y); g.lineTo(x, mid + y); } g.stroke();
    };
    bars(0, p.noise, STEP - 3); bars(1, hush.live.mute || hush.frame?.held ? p.faint : p.voice, STEP - 3);
  });
</script>
<div bind:clientWidth={w} bind:clientHeight={h}><canvas bind:this={canvas} aria-hidden="true"></canvas></div>
<style>div { position: relative; width: 100%; height: 100%; } canvas { position: absolute; inset: 0; width: 100%; height: 100%; }</style>
