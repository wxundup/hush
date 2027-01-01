<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog';
  import Badge from './Badge.svelte'; import Icon from './Icon.svelte'; import { pretty } from './keys'; import { mark } from './shapes'; import { hush } from './state.svelte';
  const on = $derived(new Map(hush.frame?.playing ?? []));
</script>
{#if hush.live.sounds.length}
<ul>{#each hush.live.sounds as c, n (c.id)}<li><button class={['deep', { on: on.has(c.id) }]} type="button" disabled={!c.ready || !hush.live.status.running} title={c.ready ? c.name : 'This sound could not be loaded'} aria-label="{on.has(c.id) ? 'Stop' : 'Play'} {c.name}" onclick={() => hush.act('sound', c.id)}>
  <Badge mark={mark(n)} icon={on.has(c.id) ? 'stop' : 'play'} size={40} /><b>{c.name}</b>{#if c.key}<small>{pretty(c.key)}</small>{/if}<i style="background:var(--{mark(n)[1]});transform:scaleX({on.get(c.id) ?? 0})"></i></button></li>{/each}</ul>
{:else}<p><button class="btn" type="button" disabled={hush.adding} onclick={async () => { const p = await open({ multiple: true, filters: [{ name: 'Sounds', extensions: ['mp3', 'wav', 'ogg', 'flac', 'm4a', 'aac', 'mp4'] }] }); if (p) hush.addSounds(p); }}><Icon name="plus" size={18} />{hush.adding ? 'Adding' : 'Add sounds'}</button></p>{/if}
<style>
  ul { display: grid; grid-template-columns: repeat(auto-fill, minmax(186px, 1fr)); gap: 10px; margin: 0; padding: 0 0 12px; list-style: none; }
  li button { position: relative; display: grid; grid-template-columns: 40px minmax(0, 1fr); align-items: center; gap: 0 12px; width: 100%; height: 64px; padding: 0 14px 0 12px; border: 0; border-radius: 20px; font: inherit; text-align: left; overflow: hidden; transition: background 120ms; } li button > :global(.badge) { grid-row: 1 / span 2; } li button:hover:not(:disabled), .on { background: var(--raised); } li button:disabled { opacity: 0.55; cursor: default; }
  b { align-self: end; overflow: hidden; font-weight: 620; line-height: 1.25; text-overflow: ellipsis; white-space: nowrap; } b:nth-last-child(2) { grid-row: 1 / span 2; align-self: center; } small { align-self: start; color: var(--soft); font-size: 13px; line-height: 1.25; } i { position: absolute; left: 0; right: 0; bottom: 0; height: 4px; transform-origin: left; } p { display: flex; align-items: center; gap: 16px; color: var(--soft); }
</style>
