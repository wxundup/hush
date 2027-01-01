<script lang="ts">
  import { begin } from './draw'; import { hush } from './state.svelte';
  let canvas = $state<HTMLCanvasElement>()!, w = $state(0), h = $state(0);
  const STEP = 3, height = (v: number) => Math.pow(Math.max(0, ((v > 1e-5 ? 20 * Math.log10(v) : -100) + 62) / 62), 1.35);
  // What the mic picks up, and in front of it what goes out. The gray that stays visible is what Hush took away.
  $effect(() => {
    hush.frame; hush.prefs.theme; if (!canvas || !w || !h) return; const { g, p } = begin(canvas), mid = h / 2, n = Math.ceil(w / STEP) + 1, first = hush.total - hush.steps.length, last = Math.floor(hush.total / STEP);
    g.strokeStyle = p.line; g.lineWidth = 1; g.beginPath(); for (const db of [-12, -36]) for (const s of [-1, 1]) { const y = Math.round(mid + s * height(10 ** (db / 20)) * (mid - 6)) + 0.5; g.moveTo(0, y); g.lineTo(w, y); } g.stroke();
    const shape = (k: 0 | 1, color: string) => {
      const v = Array.from({ length: n }, (_, i) => { const at = (last - i) * STEP - first; let m = 0; for (let j = at; j < at + STEP; j++) if (hush.steps[j]) m = Math.max(m, hush.steps[j][k]); return Math.max(0.75, height(m) * (mid - 6)); });
      g.beginPath(); v.forEach((y, i) => { const x = w - i * STEP; i ? g.lineTo(x, mid - y) : g.moveTo(x, mid - y); }); for (let i = n - 1; i >= 0; i--) g.lineTo(w - i * STEP, mid + v[i]); g.closePath(); g.fillStyle = color; g.fill();
    };
    shape(0, p.noise); shape(1, hush.live.mute || hush.frame?.held ? p.track : p.voice);
  });
</script>
<div bind:clientWidth={w} bind:clientHeight={h}><canvas bind:this={canvas} aria-hidden="true"></canvas></div>
<style>div { width: 100%; height: 100%; } canvas { display: block; width: 100%; height: 100%; }</style>
