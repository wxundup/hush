<script lang="ts">
  import type { Param } from './schema';
  type Num = Extract<Param, { min: number }>;
  let { p, value, reset, change, compact = false, off = false, name, show }: { p: Num; value: number; reset?: number; change: (v: number) => void; compact?: boolean; off?: boolean; name?: string; show?: (v: number) => string } = $props();
  const id = $props.id();
  // Frequencies and times feel even on a logarithmic track.
  const to = (v: number) => (p.log ? Math.log(v / p.min) / Math.log(p.max / p.min) : (v - p.min) / (p.max - p.min));
  const from = (t: number) => { const v = p.log ? p.min * Math.pow(p.max / p.min, t) : p.min + t * (p.max - p.min); return Math.min(p.max, Math.max(p.min, +(Math.round(v / p.step) * p.step).toFixed(3))); };
  const digits = $derived(p.step >= 1 ? 0 : p.step >= 0.1 ? 1 : 2);
  const shown = $derived(p.percent ? String(Math.round(value * 100)) : value.toFixed(digits));
  let typing = $state<string | null>(null);
  function commit() {
    if (typing === null) return;
    const v = parseFloat(typing.replace(',', '.').replace('\u2212', '-')); typing = null;
    if (Number.isFinite(v)) change(Math.min(p.max, Math.max(p.min, p.percent ? v / 100 : v)));
  }
  function key(e: KeyboardEvent) {
    const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 10, PageDown: -10 }[e.key];
    if (d) { e.preventDefault(); const s = p.log ? Math.max(p.step, value * 0.02) : p.step; change(Math.min(p.max, Math.max(p.min, +(value + d * s * (e.shiftKey ? 5 : 1)).toFixed(3)))); }
  }
</script>
<div class={['slider', { compact, off }]}>
  <input class="range" type="range" min="0" max="1" step="0.0005" value={to(value)} aria-label={name ?? p.label} aria-valuetext={show ? show(value) : `${shown} ${p.unit}`} title={reset !== undefined ? 'Double-click to reset' : undefined}
    style="--at:{to(value)}" oninput={(e) => change(from(+e.currentTarget.value))} onkeydown={key} onclick={(e) => e.stopPropagation()} ondblclick={() => reset !== undefined && change(reset)} />
  {#if reset !== undefined && !compact}<i class="mark" style="--at:{to(reset)}"></i>{/if}
  {#if show}<span class="value said">{show(value)}</span>{:else}<label class="value" for="{id}-n"><input id="{id}-n" type="text" inputmode="decimal" value={typing ?? shown.replace('-', '\u2212')} aria-label="{name ?? p.label} value" size="4"
      onclick={(e) => e.stopPropagation()} onfocus={(e) => { typing = shown; requestAnimationFrame(() => (e.target as HTMLInputElement).select()); }} oninput={(e) => (typing = e.currentTarget.value)} onblur={commit}
      onkeydown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); if (e.key === 'Escape') { typing = null; e.currentTarget.blur(); } }} /><span>{p.unit}</span></label>{/if}
</div>
<style>
  .slider { position: relative; display: grid; grid-template-columns: 1fr 92px; align-items: center; gap: 12px; }
  .compact { grid-template-columns: 1fr 74px; gap: 8px; }
  .range { appearance: none; width: 100%; height: 28px; margin: 0; background: none; cursor: pointer; }
  .range::-webkit-slider-runnable-track { height: 4px; border-radius: 2px; background: linear-gradient(to right, var(--fill) calc(7px + (100% - 14px) * var(--at)), var(--track) 0); }
  .range::-webkit-slider-thumb { appearance: none; width: 14px; height: 14px; margin-top: -5px; border-radius: 7px; background: var(--ink); transition: transform 120ms; }
  .range:hover::-webkit-slider-thumb { transform: scale(1.15); }
  .range:active::-webkit-slider-thumb { transform: scale(1.3); }
  .range:focus-visible { outline: none; }
  .range:focus-visible::-webkit-slider-thumb { box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--voice); }
  .mark { position: absolute; left: calc(7px + (100% - 104px - 14px) * var(--at)); bottom: 2px; width: 2px; height: 5px; margin-left: -1px; border-radius: 1px; background: var(--faint); pointer-events: none; }
  .value { display: flex; align-items: baseline; justify-content: flex-end; gap: 1px; color: var(--soft); cursor: text; white-space: nowrap; }
  .value input { width: 5ch; padding: 3px 4px; border: 0; border-radius: 4px; background: none; color: var(--ink); font: inherit; font-weight: 550; text-align: right; }
  .value input:hover, .value input:focus { background: var(--raised); }
  .value span { min-width: 2.2ch; font-size: 13px; }
  .said { padding-right: 4px; cursor: default; color: var(--ink); font-weight: 550; }
  .off { opacity: 0.45; }
  @container (max-width: 420px) { .compact { grid-template-columns: 1fr 58px; gap: 4px; } .compact .value input { width: 4.2ch; padding-inline: 2px; } .compact .value span { min-width: 1.4ch; } }
</style>
