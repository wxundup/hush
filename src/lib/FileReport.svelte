<script lang="ts">
  import Icon from './Icon.svelte'; import { byId } from './schema'; import { hush } from './state.svelte';
  const i = $derived(hush.item);
</script>
{#if i?.state === 'failed'}<h2>Hush could not open this file</h2><p>{i.error}</p>
{:else if !i?.report}<h2>Listening to the file</h2><p>Hush measures its noise, echo and level, then picks every setting to match.</p>
{:else}
  <h2>What Hush heard</h2>
  <ul>{#each i.report.notes as n (n.id + n.text)}<li class={{ bad: n.level === 2, good: n.level === 0 }}><Icon name={n.level === 0 ? 'check' : 'warning'} size={18} />{#if byId[n.id]}<button type="button" onclick={() => hush.open(n.id)}>{n.text}</button>{:else}<span>{n.text}</span>{/if}</li>{/each}</ul>
  <p>Press play and change anything on the left. You hear it straight away, and the cleaned file follows by itself.</p>
  <button class="btn" type="button" title="Throws away your changes to this file. Ctrl+Z brings them back." onclick={() => hush.tuneFile()}><Icon name="magic-wand" size={18} />Tune to this file again</button>
{/if}
<style>
  h2 { margin-bottom: 8px; } p { margin-bottom: 14px; color: var(--soft); text-wrap: pretty; }
  ul { display: grid; gap: 10px; margin: 12px 0 20px; padding: 0; list-style: none; } li { display: flex; gap: 10px; } li :global(.icon) { margin-top: 1px; color: var(--voice); } .good :global(.icon) { color: var(--soft); } .bad :global(.icon) { color: var(--bad); }
  li button { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; } li button:hover { text-decoration: underline; text-underline-offset: 3px; }
</style>
