<script lang="ts">
  import { hush } from './state.svelte'; import { dial, isOn, voices, wear } from './voices';
  const v = $derived(hush.mic.voice), px = (p: number) => ((p + 12) / 24) * 100, py = (s: number) => ((6 - s) / 12) * 100, half = (x: number, m: number) => Math.min(m, Math.max(-m, Math.round(x * 2) / 2));
  const at = $derived(v.on ? [v.pitch, v.size] : [0, 0]);
  let pad = $state<HTMLElement>()!, held = $state(false);
  function move(e: PointerEvent) { const r = pad.getBoundingClientRect(); dial({ pitch: half(((e.clientX - r.left) / r.width) * 24 - 12, 12), size: half(6 - ((e.clientY - r.top) / r.height) * 12, 6) }); }
  function key(e: KeyboardEvent) { const d = { ArrowRight: [0.5, 0], ArrowLeft: [-0.5, 0], ArrowUp: [0, 0.5], ArrowDown: [0, -0.5] }[e.key]; if (!d) return; e.preventDefault(); dial({ pitch: half(at[0] + d[0], 12), size: half(at[1] + d[1], 6) }); }
</script>
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="pad" bind:this={pad} onpointerdown={(e) => { if (e.button || (e.target as HTMLElement).closest('.name')) return; held = true; pad.setPointerCapture(e.pointerId); move(e); }} onpointermove={(e) => held && move(e)} onpointerup={() => (held = false)} onpointercancel={() => (held = false)}>
  <i class="x"></i><i class="y"></i>
  {#each voices as o (o.id)}<button class={['name', { low: Math.abs(o.pitch) === 2, left: o.pitch === -2, right: o.pitch === 2, on: isOn(o) }]} type="button" aria-pressed={isOn(o)} style="left:{px(o.pitch)}%;top:{py(o.size)}%" onclick={() => wear(o)}><span>{o.label}</span></button>{/each}
  <div class={['you', { held, off: !v.on }]} style="left:{px(at[0])}%;top:{py(at[1])}%" role="slider" tabindex="0" aria-label="Your voice. Left and right change the pitch, up and down the body size" aria-valuemin="-12" aria-valuemax="12" aria-valuenow={at[0]} aria-valuetext="Pitch {at[0]}, body size {at[1]} semitones" onkeydown={key}></div>
  <b class="l">Deeper</b><b class="r">Higher</b><b class="t">Smaller body</b><b class="b">Bigger body</b>
</div>
<style>
  .pad { position: relative; height: 236px; border-radius: 8px; background: var(--well); overflow: hidden; cursor: crosshair; touch-action: none; } i { position: absolute; background: var(--line); } .x { left: 0; right: 0; top: 50%; height: 1px; } .y { top: 0; bottom: 0; left: 50%; width: 1px; }
  .name { position: absolute; width: 24px; height: 24px; margin: -12px; padding: 0; border: 0; border-radius: 12px; background: none; color: var(--soft); font: inherit; font-size: 13px; } .name::before { content: ''; position: absolute; inset: 9px; border-radius: 3px; background: var(--faint); } .name span { position: absolute; left: 50%; bottom: 22px; transform: translateX(-50%); white-space: nowrap; } .low span { bottom: auto; top: 22px; } .left span { left: auto; right: 4px; transform: none; } .right span { left: 4px; transform: none; } .name:hover, .on { color: var(--ink); } .on { font-weight: 620; } .name:focus-visible { outline-offset: -2px; }
  .you { position: absolute; width: 18px; height: 18px; margin: -9px; border-radius: 9px; background: var(--voice); box-shadow: 0 0 0 4px var(--well); cursor: grab; } .you.off { background: var(--fill); } .held { cursor: grabbing; }
  b { position: absolute; color: var(--faint); font-size: 12.5px; font-weight: 450; pointer-events: none; } .l { left: 10px; bottom: calc(50% + 4px); } .r { right: 10px; bottom: calc(50% + 4px); } .t { left: calc(50% + 8px); top: 6px; } .b { left: calc(50% + 8px); bottom: 6px; }
</style>
