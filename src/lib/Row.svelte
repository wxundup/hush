<script lang="ts">
  import Badge from './Badge.svelte'; import Choice from './Choice.svelte'; import Select from './Select.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { eqCurve, fOf } from './draw'; import type { Feature, Param } from './schema'; import { marks } from './shapes'; import { hush } from './state.svelte';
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
  <Badge mark={marks[f.group]} icon={f.icon} {off} />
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
  .row { display: grid; grid-template-columns: 30px minmax(118px, 0.7fr) minmax(0, 1fr) 62px 38px; align-items: center; gap: 10px; min-height: 42px; padding: 0 10px 0 8px; border-radius: 15px; cursor: pointer; } .row:hover { background: color-mix(in oklab, var(--raised) 55%, transparent); } .chosen, .chosen:hover { background: var(--raised); } .chosen.off :global(.badge > svg) { fill: var(--track); }
  .name { padding: 6px 0; border: 0; background: none; color: inherit; font: inherit; font-weight: 560; line-height: 1.2; text-align: left; } .chosen .name { font-weight: 680; } .off .name { color: var(--soft); }
  .bare .name { grid-column: 2 / 4; } .bare .ctl { display: none; } .ctl { min-width: 0; } .ctl :global(.choice) { width: 100%; } .ctl :global(.select) { display: flex; } .ctl :global(select) { width: 100%; height: 30px; } .chosen .ctl :global(select) { background: var(--hover); } .off .ctl :global(.select) { opacity: 0.6; } svg { display: block; width: 100%; height: 24px; } path { fill: none; stroke: var(--fill); stroke-width: 2; vector-effect: non-scaling-stroke; } .off path { opacity: 0.5; }
  .now { color: var(--soft); font-size: 13px; line-height: 1.2; text-align: right; } .val { display: none; white-space: nowrap; } .fixed { color: var(--soft); font-size: 13px; text-align: center; }
  @container (min-width: 490px) { .row { grid-template-columns: 30px minmax(126px, 0.7fr) minmax(0, 1fr) 62px 70px 38px; } .val { display: block; text-align: right; } .now { white-space: nowrap; } }
  .found { display: flex; flex-wrap: wrap; gap: 4px; padding: 0 12px 8px 48px; } .found button { padding: 4px 9px; border: 0; border-radius: 8px; background: var(--raised); color: var(--ink); font: inherit; font-size: 13px; } .found button:hover { background: var(--hover); }
</style>
