<script lang="ts">
  import { begin } from './draw'; import { hush } from './state.svelte';
  let canvas = $state<HTMLCanvasElement>()!; let w = $state(0);
  const LO = 55, HI = 700, lines = [100, 200, 400];
  const y = (f: number, h: number) => h - (Math.log(f / LO) / Math.log(HI / LO)) * h;
  const last = (k: string) => { const t = hush.traces[k] ?? []; for (let i = t.length - 1; i > t.length - 40 && i >= 0; i--) if (t[i] > 0) return t[i]; return 0; };
  const now = $derived.by(() => { hush.frame; return [last('pitchIn'), last('pitchOut')]; });
  $effect(() => {
    hush.frame; if (!canvas || !w) return;
    const { g, h, p } = begin(canvas);
    g.strokeStyle = p.line; g.lineWidth = 1; g.beginPath(); for (const f of lines) { const v = Math.round(y(f, h)) + 0.5; g.moveTo(0, v); g.lineTo(w, v); } g.stroke();
    for (const [k, color, wide] of [['pitchIn', p.noise, 2], ['pitchOut', p.voice, 2.5]] as const) {
      const t = hush.traces[k] ?? []; let pen = false; g.beginPath();
      t.forEach((f, i) => { const x = (i / (t.length - 1)) * w; if (f > 0) { pen ? g.lineTo(x, y(f, h)) : g.moveTo(x, y(f, h)); pen = true; } else pen = false; });
      g.strokeStyle = color; g.lineWidth = wide; g.lineCap = g.lineJoin = 'round'; g.stroke();
    }
  });
</script>
<figure>
  <div class="plot" bind:clientWidth={w}><canvas bind:this={canvas} aria-hidden="true"></canvas>{#each lines as f (f)}<span style="top:{y(f, 112)}px">{f} Hz</span>{/each}</div>
  <figcaption>{#if now[1]}<i class="in"></i>You, {now[0].toFixed(0)} Hz<i class="out"></i>What others hear, {now[1].toFixed(0)} Hz{:else}Switch it on and talk to see your pitch{/if}</figcaption>
</figure>
<style>
  figure { margin: 0; } .plot { position: relative; height: 112px; border-radius: 8px; background: var(--well); overflow: hidden; } canvas { width: 100%; height: 100%; display: block; }
  span { position: absolute; left: 8px; color: var(--faint); font-size: 12px; line-height: 14px; } figcaption { display: flex; align-items: center; gap: 6px; margin-top: 6px; color: var(--soft); font-size: 13px; }
  i { width: 12px; height: 3px; border-radius: 2px; background: var(--noise); } .out { margin-left: 12px; background: var(--voice); }
</style>
