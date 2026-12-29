<script lang="ts">
  import { begin } from './draw';
  import { hush } from './state.svelte';
  let { name }: { name: string } = $props();
  let canvas = $state<HTMLCanvasElement>()!; let w = $state(0);
  const both = $derived(name === 'autoGain' || name === 'loudness');
  const span = $derived(name === 'clip' ? 1 : name === 'autoGain' ? 30 : ['noise', 'room', 'echo', 'focus'].includes(name) ? 36 : name === 'loudness' ? 12 : 18);
  const now = $derived.by(() => { hush.frame; return hush.traces[name]?.at(-1) ?? 0; });
  const text = $derived(name === 'clip' ? (now > 0.3 ? 'Repairing now' : 'No distortion right now') : Math.abs(now) < 0.5 ? 'Not changing anything right now' : `${now > 0 ? 'Up' : 'Down'} ${Math.abs(now).toFixed(1)} dB right now`);
  $effect(() => {
    hush.frame; if (!canvas || !w) return;
    const { g, h, p } = begin(canvas), t = hush.traces[name] ?? [], zero = both ? h / 2 : 1;
    g.strokeStyle = p.line; g.lineWidth = 1; g.beginPath();
    for (let i = 1; i < 4; i++) { const y = Math.round((h * i) / 4) + 0.5; g.moveTo(0, y); g.lineTo(w, y); } g.stroke();
    if (t.length < 2) return;
    const y = (v: number) => (name === 'clip' ? v * h : zero - (v / span) * (both ? h / 2 : h));
    g.beginPath(); g.moveTo(0, zero); t.forEach((v, i) => g.lineTo((i / (t.length - 1)) * w, y(v))); g.lineTo(w, zero); g.closePath();
    g.fillStyle = p.fill; g.globalAlpha = 0.35; g.fill(); g.globalAlpha = 1;
    g.beginPath(); t.forEach((v, i) => { const x = (i / (t.length - 1)) * w; i ? g.lineTo(x, y(v)) : g.moveTo(x, y(v)); }); g.strokeStyle = p.ink; g.lineWidth = 1.5; g.stroke();
  });
</script>
<figure>
  <div class="plot" bind:clientWidth={w}><canvas bind:this={canvas} aria-hidden="true"></canvas>
    {#if name !== 'clip'}<span class="top">{both ? `+${span}` : '0'} dB</span><span class="low">&minus;{span} dB</span>{/if}</div>
  <figcaption>{text}</figcaption>
</figure>
<style>
  figure { margin: 0; } .plot { position: relative; height: 112px; border-radius: 8px; background: var(--well); overflow: hidden; } canvas { width: 100%; height: 100%; display: block; }
  span { position: absolute; left: 8px; color: var(--faint); font-size: 12px; } .top { top: 4px; } .low { bottom: 4px; }
  figcaption { margin-top: 6px; color: var(--soft); font-size: 13px; }
</style>
