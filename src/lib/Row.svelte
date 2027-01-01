<script lang="ts">
  import Choice from './Choice.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { eqCurve, fOf } from './draw'; import type { Feature, Param } from './schema'; import { hush } from './state.svelte';
  let { f, params = [] }: { f: Feature; params?: Param[] } = $props();
  const s = $derived(hush.sound[f.id]), p = $derived(f.params.find((p) => p.key === f.main)), off = $derived(!f.always && !s.on), chosen = $derived(hush.selected === f.id);
  const reading = $derived(hush.readings && !off && hush.flowing ? f.reading(hush.readings) : '');
  const value = $derived(!p || 'options' in p || 'toggle' in p ? '' : p.percent ? `${Math.round(s[p.key] * 100)}%` : `${(+s[p.key].toFixed(p.step >= 1 ? 0 : p.step >= 0.1 ? 1 : 2)).toString().replace('-', '\u2212')} ${p.unit}`);
  const curve = $derived(f.id !== 'eq' ? '' : Array.from({ length: 41 }, (_, i) => `${i ? 'L' : 'M'}${i * 5} ${(12 - eqCurve(s, fOf(i, 40)) * 0.7).toFixed(1)}`).join(''));
  const pick = (spot = '') => { hush.selected = f.id; hush.spot = spot; };
</script>
<!-- The name is the real button; clicking anywhere else on the row is a shortcut for it. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class={['row', { off, chosen, bare: !p && f.id !== 'eq' }]} onclick={() => pick()}>
  <button class="name" type="button" aria-current={chosen} onclick={(e) => { e.stopPropagation(); pick(); }}>{f.name}</button>
  <div class="ctl">
    {#if !p && f.id === 'eq'}<svg viewBox="0 0 200 24" preserveAspectRatio="none" aria-hidden="true"><path d={curve} /></svg>
    {:else if !p}<span></span>
    {:else if 'options' in p && p.options.length > 2}<Select label="{f.name}, {p.label}" value={s[p.key]} options={p.options} change={(v) => hush.edit(f.id, p.key, v)} />
    {:else if 'options' in p}<Choice small value={s[p.key]} options={p.options} label="{f.name}, {p.label}" change={(v) => hush.edit(f.id, p.key, v)} />
    {:else if !('toggle' in p)}<Slider {p} compact {off} value={s[p.key]} reset={hush.base[f.id][p.key]} name="{f.name}, {p.label}" change={(v) => hush.edit(f.id, p.key, v)} />{/if}
  </div>
  <span class="val">{value}</span><span class="now">{reading}</span>
  {#if f.always}<span class="fixed" title="Always on, so nothing ever distorts">On</span>{:else}<Switch on={s.on} label={f.name} change={(v) => hush.edit(f.id, 'on', v)} />{/if}
</div>
{#if params.length}<div class="found">{#each params as q (q.key)}<button type="button" onclick={() => pick(q.key)}>{q.label}</button>{/each}</div>{/if}
<style>
  .row { display: grid; grid-template-columns: minmax(126px, 0.7fr) minmax(0, 1fr) 68px 36px; align-items: center; gap: 10px; min-height: 40px; padding: 0 12px; border-radius: 7px; cursor: pointer; } .row:hover { background: color-mix(in oklab, var(--raised) 55%, transparent); } .chosen, .chosen:hover { background: var(--raised); }
  .name { padding: 6px 0; border: 0; background: none; color: inherit; font: inherit; font-weight: 530; line-height: 1.25; text-align: left; } .chosen .name { font-weight: 620; } .off .name { color: var(--faint); } .off.chosen .name { color: var(--soft); }
  .bare .name { grid-column: 1 / 3; } .bare .ctl { display: none; } .ctl { min-width: 0; } .ctl :global(.choice) { width: 100%; } .ctl :global(.select) { display: flex; } .ctl :global(select) { width: 100%; height: 30px; } .chosen .ctl :global(select) { background: var(--hover); } .off .ctl :global(.select) { opacity: 0.55; } svg { display: block; width: 100%; height: 24px; } path { fill: none; stroke: var(--fill); stroke-width: 1.5; vector-effect: non-scaling-stroke; } .off path { opacity: 0.45; }
  .now { color: var(--soft); font-size: 13px; text-align: right; white-space: nowrap; } .val { display: none; white-space: nowrap; } .fixed { color: var(--soft); font-size: 13px; text-align: center; }
  @container (min-width: 470px) { .row { grid-template-columns: minmax(126px, 0.7fr) minmax(0, 1fr) 66px 70px 36px; } .val { display: block; text-align: right; } }
  .found { display: flex; flex-wrap: wrap; gap: 4px; padding: 0 12px 8px; } .found button { padding: 4px 8px; border: 0; border-radius: 5px; background: var(--raised); color: var(--ink); font: inherit; font-size: 13px; } .found button:hover { background: var(--hover); }
</style>
