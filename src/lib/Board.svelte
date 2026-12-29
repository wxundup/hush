<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { getCurrentWebview } from '@tauri-apps/api/webview'; import { open } from '@tauri-apps/plugin-dialog';
  import Icon from './Icon.svelte'; import Keys from './Keys.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte';
  import { clock } from './draw'; import { hush } from './state.svelte'; import type { Clip } from './types';
  const kinds = ['mp3', 'wav', 'ogg', 'flac', 'm4a', 'aac', 'mp4'];
  let over = $state(false);
  const clips = $derived(hush.live.sounds), f = $derived(hush.frame), on = $derived(new Map(f?.playing ?? []));
  const db = { key: 'g', label: 'Volume', help: '', min: -30, max: 12, step: 1, unit: 'dB' };
  $effect(() => { const off = getCurrentWebview().onDragDropEvent(({ payload: p }) => { over = p.type === 'enter' || p.type === 'over'; if (p.type === 'drop') hush.addSounds(p.paths); }); return () => { off.then((f) => f()); }; });
  async function choose() { const p = await open({ multiple: true, filters: [{ name: 'Sounds', extensions: kinds }] }); if (p) hush.addSounds(p); }
  const put = (c: Clip, part: Partial<Clip>) => { Object.assign(c, part); hush.setClip(c); };
</script>
<div class="page">
  <section class={['board', { over }]} aria-label="Sounds">
    <header><h2>Soundboard</h2>
      <button class="btn plain" type="button" disabled={!on.size} onclick={() => hush.act('stopSounds')}><Icon name="stop" size={18} />Stop all</button>
      <button class="btn main" type="button" disabled={hush.adding} onclick={choose}><Icon name="plus" size={18} />{hush.adding ? 'Adding' : 'Add sounds'}</button></header>
    {#if clips.length}
      <ul>{#each clips as c (c.id)}
        <li class={{ on: on.has(c.id) }}><i style="transform:scaleX({on.get(c.id) ?? 0})"></i>
          <button class="btn icon" type="button" disabled={!c.ready || !hush.live.status.running} title={c.ready ? '' : 'This sound could not be loaded'} aria-label="{on.has(c.id) ? 'Stop' : 'Play'} {c.name}" onclick={() => hush.act('sound', c.id)}><Icon name={on.has(c.id) ? 'stop' : 'play'} size={18} /></button>
          <input value={c.name} aria-label="Name" maxlength="60" onchange={(e) => put(c, { name: e.currentTarget.value })} onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
          <Slider p={db} compact value={c.gain} reset={0} name="{c.name} volume" change={(v) => put(c, { gain: v })} />
          <Keys label={c.name} value={c.key} change={(v) => put(c, { key: v })} />
          <button class="btn icon plain" type="button" title="Remove" aria-label="Remove {c.name}" onclick={() => invoke('remove_sound', { id: c.id })}><Icon name="trash" size={18} /></button></li>{/each}</ul>
    {:else}<div class="empty"><h3>{over ? 'Let go to add them' : 'Drop sound files here'}</h3><p>MP3, WAV, OGG, FLAC or M4A, up to 5 minutes each. Hush sets them to the same loudness as your voice.</p></div>{/if}
  </section>
  <aside>
    <section><h2>Playing</h2>
      <div class="set"><h3>Volume of all sounds</h3><Slider p={db} value={hush.prefs.soundVolume} reset={0} name="Volume of all sounds" change={(v) => hush.setPrefs({ soundVolume: v })} /></div>
      <div class="set line"><div><h3>Hear them myself</h3><p>Plays them in the headphones picked under Devices.</p></div><Switch label="Hear them myself" on={hush.prefs.hearSounds} change={(v) => hush.setPrefs({ hearSounds: v })} /></div>
      {#if hush.live.mute}<p class="warn">You are muted, so nobody else hears the sounds.</p>{/if}
    </section>
    <section><h2>Recording</h2>
      <p>Records what others hear: your clean voice and your sounds.</p>
      <div class="acts"><button class={['btn', { rec: f?.file != null }]} type="button" disabled={!hush.live.status.running && f?.file == null} onclick={() => hush.act('record')}><Icon name={f?.file != null ? 'stop' : 'record'} size={18} />{f?.file != null ? `Stop, ${clock(f.file)}` : 'Record'}</button>
        <button class="btn" type="button" title="Hush always keeps the last half minute in memory. It is only written to disk when you press this." onclick={() => hush.act('replay')}><Icon name="clock-counter-clockwise" size={18} />Save last 30 seconds</button>
        <button class="btn plain" type="button" onclick={() => invoke('open_recordings').catch((e) => hush.say(String(e)))}><Icon name="folder-open" size={18} />Open folder</button></div>
    </section>
  </aside>
</div>
<style>
  .page { height: 100%; display: grid; grid-template-columns: minmax(0, 1fr) clamp(300px, 32%, 400px); } .board { display: flex; flex-direction: column; min-height: 0; padding: 16px 8px 0 20px; container-type: inline-size; } .over { background: var(--voice-soft); }
  header { display: flex; align-items: center; gap: 8px; padding: 0 12px 12px 0; } header h2 { flex: 1; }
  ul { flex: 1; min-height: 0; margin: 0; padding: 0 0 16px; list-style: none; overflow-y: auto; scrollbar-gutter: stable; }
  li { position: relative; display: grid; grid-template-columns: 36px minmax(90px, 1fr) minmax(130px, 0.9fr) auto 36px; align-items: center; gap: 10px; min-height: 48px; padding: 0 8px; border-radius: 8px; overflow: hidden; } li:hover { background: var(--panel); } li.on { background: var(--raised); }
  li > i { position: absolute; inset: auto 0 0; height: 2px; background: var(--voice); transform-origin: left; } li.on .icon:first-of-type { border-color: var(--voice); color: var(--voice); }
  input { min-width: 0; height: 32px; padding: 0 8px; border: 0; border-radius: 6px; background: none; color: var(--ink); font: inherit; font-weight: 600; text-overflow: ellipsis; } input:hover, input:focus { background: var(--well); }
  .empty { flex: 1; display: grid; align-content: center; justify-items: center; gap: 6px; margin: 0 12px 20px 0; border: 1.5px dashed var(--line); border-radius: 12px; text-align: center; } .empty p { max-width: 44ch; } .empty h3 { font-size: 16px; }
  aside { overflow-y: auto; padding: 20px; border-left: 1px solid var(--line); background: var(--panel); } aside section { padding-bottom: 32px; } aside h2 { margin-bottom: 14px; } .set { margin-bottom: 18px; } .line { display: flex; align-items: center; justify-content: space-between; gap: 20px; }
  p { color: var(--soft); text-wrap: pretty; } .line p { font-size: 13px; } .warn { color: var(--bad); } .acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; } .rec { border-color: var(--bad); color: var(--bad); }
  @container (max-width: 560px) { li { grid-template-columns: 36px minmax(80px, 1fr) auto 36px; } li > :global(.slider) { display: none; } }
</style>
