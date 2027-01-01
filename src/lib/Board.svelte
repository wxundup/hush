<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { getCurrentWebview } from '@tauri-apps/api/webview'; import { open } from '@tauri-apps/plugin-dialog';
  import Icon from './Icon.svelte'; import Keys from './Keys.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { hush } from './state.svelte'; import type { Clip } from './types';
  let over = $state(false);
  const clips = $derived(hush.live.sounds), on = $derived(new Map(hush.frame?.playing ?? []));
  const db = { key: 'g', label: 'Volume', help: '', min: -30, max: 12, step: 1, unit: 'dB' };
  $effect(() => { const off = getCurrentWebview().onDragDropEvent(({ payload: p }) => { over = p.type === 'enter' || p.type === 'over'; if (p.type === 'drop') hush.addSounds(p.paths); }); return () => { off.then((f) => f()); }; });
  const put = (c: Clip, part: Partial<Clip>) => { Object.assign(c, part); hush.setClip(c); };
  async function add() { const p = await open({ multiple: true, filters: [{ name: 'Sounds', extensions: ['mp3', 'wav', 'ogg', 'flac', 'm4a', 'aac', 'mp4'] }] }); if (p) hush.addSounds(p); }
</script>
<div class={['page', { over }]}>
  <header><h2>Sounds</h2><button class="btn plain" type="button" onclick={() => invoke('open_recordings').catch((e) => hush.say(String(e)))}><Icon name="folder-open" size={18} />Recordings</button><button class="btn" type="button" disabled={!on.size} onclick={() => hush.act('stopSounds')}><Icon name="stop" size={18} />Stop all</button><button class="btn main" type="button" disabled={hush.adding} onclick={add}><Icon name="plus" size={18} />{hush.adding ? 'Adding' : 'Add sounds'}</button></header>
  <div class="mix"><div class="vol"><h3>Volume of all sounds</h3><Slider p={db} value={hush.prefs.soundVolume} reset={0} name="Volume of all sounds" change={(v) => hush.setPrefs({ soundVolume: v })} /></div>
    <label title="In the headphones picked in Settings">Hear them myself<Switch label="Hear them myself" on={hush.prefs.hearSounds} change={(v) => hush.setPrefs({ hearSounds: v })} /></label></div>
  {#if hush.live.mute && clips.length}<p class="warn" role="status">You are muted, so nobody else hears the sounds.</p>{/if}
  <div class="scroll">
    {#if over || !clips.length}<div class="none"><h2>{over ? 'Let go to add them' : 'Drop sound files here'}</h2><p>MP3, WAV, OGG, FLAC or M4A, up to 5 minutes each. Hush sets them to the same loudness as your voice.</p></div>
    {:else}<table><thead><tr><th></th><th>Name</th><th>Shortcut</th><th>Volume</th><th></th></tr></thead><tbody>
      {#each clips as c (c.id)}<tr class={{ on: on.has(c.id) }}>
        <td class="go"><button class="btn icon" type="button" disabled={!c.ready || !hush.live.status.running} title={c.ready ? undefined : 'This sound could not be loaded'} aria-label="{on.has(c.id) ? 'Stop' : 'Play'} {c.name}" onclick={() => hush.act('sound', c.id)}><Icon name={on.has(c.id) ? 'stop' : 'play'} size={18} /></button></td>
        <td><input class="box" value={c.name} aria-label="Name" maxlength="60" onchange={(e) => put(c, { name: e.currentTarget.value })} onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()} /><i style="transform:scaleX({on.get(c.id) ?? 0})"></i></td>
        <td class="key"><Keys label={c.name} value={c.key} change={(v) => put(c, { key: v })} /></td>
        <td class="gain"><Slider p={db} value={c.gain} reset={0} name="{c.name} volume" change={(v) => put(c, { gain: v })} /></td>
        <td class="bin"><button class="btn icon plain" type="button" title="Remove" aria-label="Remove {c.name}" onclick={() => invoke('remove_sound', { id: c.id })}><Icon name="trash" size={18} /></button></td></tr>{/each}</tbody></table>{/if}
  </div>
</div>
<style>
  .page { height: 100%; display: flex; flex-direction: column; } header { display: flex; align-items: center; gap: 8px; padding: 14px 20px 10px; } header h2 { flex: 1; } .mix { display: flex; align-items: center; gap: 40px; padding: 4px 20px 14px; border-bottom: 1px solid var(--line); } .vol { flex: 0 1 460px; display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 20px; } .mix h3, label { font-weight: 530; white-space: nowrap; } label { display: flex; align-items: center; gap: 12px; }
  .warn { padding: 10px 20px 0; color: var(--bad); } .scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 0 20px 20px; }
  .none { height: 100%; display: grid; place-content: center; justify-items: center; gap: 6px; text-align: center; } .none p { max-width: 46ch; color: var(--soft); text-wrap: pretty; } .over .none { border: 1px dashed var(--soft); border-radius: 8px; margin-top: 16px; }
  table { width: 100%; border-collapse: collapse; } th { padding: 12px 8px 6px; color: var(--soft); font-size: 13.5px; font-weight: 500; text-align: left; } th:nth-child(2) { padding-left: 21px; } td { padding: 6px 8px; border-bottom: 1px solid var(--line); } .go { width: 44px; padding-left: 0; } .bin { width: 44px; padding-right: 0; } .key { width: 200px; } .gain { width: 31%; } td:nth-child(2) { position: relative; }
  .box { width: 100%; background: none; font-weight: 560; } .box:hover { background: var(--panel); } .box:focus { background: var(--well); } i { position: absolute; left: 21px; right: 8px; bottom: -1px; height: 2px; background: var(--voice); transform-origin: left; }
  @media (max-width: 1000px) { .key { width: 150px; } .mix { gap: 24px; } }
</style>
