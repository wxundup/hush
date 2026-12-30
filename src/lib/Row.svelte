<script lang="ts">
  import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { eqCurve, fOf } from './draw'; import type { Feature, Param } from './schema'; import { hush } from './state.svelte';
  let { f, params = [] }: { f: Feature; params?: Param[] } = $props();
  const s = $derived(hush.sound[f.id]); const p = $derived(f.params.find((p) => p.key === f.main)); const off = $derived(!f.always && !s.on);
  const reading = $derived(hush.readings && !off && hush.flowing ? f.reading(hush.readings) : '');
  const curve = $derived(f.id !== 'eq' ? '' : Array.from({ length: 41 }, (_, i) => `${i ? 'L' : 'M'}${i * 5} ${(14 - eqCurve(s, fOf(i, 40)) * 0.8).toFixed(1)}`).join(''));
</script>
<!-- The name is the real button; clicking anywhere else on the row is a shortcut for it. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class={['row', { off, sel: hush.selected === f.id }]} onclick={() => hush.open(f.id)}>
  <span class="ic"><Icon name={f.icon} /></span>
  <button class="name" type="button" aria-current={hush.selected === f.id} onclick={(e) => { e.stopPropagation(); hush.open(f.id); }}>{f.name}</button>
  <div class="ctl">
    {#if !p && f.id === 'eq'}<svg viewBox="0 0 200 28" preserveAspectRatio="none" aria-hidden="true"><path d={curve} /></svg>
    {:else if !p}<span></span>
    {:else if 'options' in p && p.options.length > 5}<Select label="{f.name}, {p.label}" value={s[p.key]} options={p.options} change={(v) => hush.edit(f.id, p.key, v)} />
    {:else if 'options' in p}<Choice small value={s[p.key]} options={p.options} label="{f.name}, {p.label}" change={(v) => hush.edit(f.id, p.key, v)} />
    {:else if !('toggle' in p)}<Slider {p} compact {off} value={s[p.key]} reset={hush.base[f.id][p.key]} name="{f.name}, {p.label}" change={(v) => hush.edit(f.id, p.key, v)} />{/if}
  </div>
  <span class="read">{reading}</span>
  {#if f.always}<span class="fixed">Always on</span>{:else}<Switch on={s.on} label={f.name} change={(v) => hush.edit(f.id, 'on', v)} />{/if}
</div>
{#if params.length}<div class="found">{#each params as q (q.key)}<button type="button" onclick={() => hush.open(f.id, q.key)}>{q.label}</button>{/each}</div>{/if}
<style>
  .row { display: grid; grid-template-columns: 20px 142px minmax(0, 1fr) 82px 36px; align-items: center; gap: 12px; min-height: 42px; padding: 0 12px; border-radius: 8px; cursor: pointer; }
  .row:hover { background: var(--panel); } .sel, .sel:hover { background: var(--raised); }
  .ic { display: grid; color: var(--soft); } .sel .ic { color: var(--ink); }
  .name { padding: 6px 0; border: 0; background: none; color: inherit; font: inherit; font-weight: 600; text-align: left; white-space: nowrap; }
  .off .name, .off .ic { color: var(--faint); }
  .ctl { min-width: 0; } .ctl :global(.choice) { width: 100%; max-width: 300px; } svg { display: block; width: calc(100% - 82px); height: 28px; } path { fill: none; stroke: var(--fill); stroke-width: 2; vector-effect: non-scaling-stroke; } .off path { opacity: 0.45; }
  .read { color: var(--soft); font-size: 13px; text-align: right; white-space: nowrap; }
  .fixed { width: 36px; color: var(--faint); font-size: 12px; line-height: 1.15; text-align: center; }
  .found { display: flex; flex-wrap: wrap; gap: 4px; padding: 0 12px 8px 44px; } .found button { padding: 4px 8px; border: 0; border-radius: 6px; background: var(--well); color: var(--ink); font: inherit; font-size: 13px; } .found button:hover { background: var(--hover); }
  @container (max-width: 560px) { .row { grid-template-columns: 20px 132px minmax(0, 1fr) 36px; } .read { display: none; } }
  @container (max-width: 420px) { .row { grid-template-columns: 20px 124px minmax(0, 1fr) 36px; gap: 8px; } }
</style>
