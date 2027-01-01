<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import Badge from './Badge.svelte'; import Choice from './Choice.svelte'; import Keys from './Keys.svelte'; import Select from './Select.svelte'; import Setup from './Setup.svelte'; import Slider from './Slider.svelte'; import Switch from './Switch.svelte'; import Themes from './Themes.svelte';
  import { inputs, outputs, pickOutput } from './devices'; import { doing } from './look'; import { hush } from './state.svelte';
  const tabs = [['devices', 'Sound devices'], ['keys', 'Talking and shortcuts'], ['app', 'App and updates']] as const;
  const c = $derived(hush.chosen), p = $derived(hush.prefs);
  const u = $derived(hush.update), busy = $derived(u.state === 'loading' || u.state === 'installing'); const news = $derived([...new Set(u.notes.split('\n').filter((l) => l.startsWith('- ')).map((l) => l.slice(2)))]);
  const speakers = $derived(hush.live.devices.outputs.filter((d) => d.kind !== 'hush')); const real = $derived(speakers.filter((d) => d.kind === 'real')); const std = $derived(real.find((d) => d.default) ?? real[0]);
  const play = (cur: string) => [{ value: '', label: std ? `Windows default, ${std.name}` : 'Windows default' }, ...speakers.map((d) => ({ value: d.id, label: d.name })), ...(cur && !speakers.some((d) => d.id === cur) ? [{ value: cur, label: 'Unplugged device' }] : [])];
  const binds = [['muteKey', 'Mute'], ['toggleKey', 'Cleaning on or off'], ['voiceKey', 'Voice changer on or off'], ['recordKey', 'Start or stop recording'], ['replayKey', 'Save the last 30 seconds'], ['stopKey', 'Stop all sounds'], ['coverKey', 'Cover my camera'], ['lookKey', 'Camera look on or off'], ['blurKey', 'Background blur on or off']] as const;
</script>
<div class="page">
<header><h2>Settings</h2><div role="tablist" aria-label="Settings">{#each tabs as [id, name] (id)}<button class="btn" type="button" role="tab" aria-selected={hush.tab === id} onclick={() => (hush.tab = id)}>{name}</button>{/each}</div></header>
{#key hush.tab}<div class="scroll"><div class="cols">
{#if hush.tab === 'devices'}
  <section><h2><Badge dark mark={['circle', 'one']} icon="microphone" size={36} />Your microphone</h2>
    <div class="set"><h3>Microphone</h3><Select label="Microphone" value={c.input} options={inputs()} change={(v) => hush.setDevices({ input: v })} /></div>
    <div class="set"><h3>Level before cleaning</h3><Slider p={{ key: 'g', label: 'Level before cleaning', help: '', min: -24, max: 36, step: 1, unit: 'dB' }} value={c.inputGain} reset={0} change={(v) => hush.setDevices({ inputGain: v })} /><p>Leave at 0 with auto gain on.</p></div>
    <div class="set"><h3>Channel</h3><Choice label="Channel" value={c.channel} options={[{ value: 'mix', label: 'Both' }, { value: 'left', label: 'Left' }, { value: 'right', label: 'Right' }]} change={(v) => hush.setDevices({ channel: v as any })} /><p>Pick one side if you only hear yourself in one ear.</p></div>
    <div class="set line"><div><h3>Skip Windows effects</h3><p>So nothing gets cleaned twice.</p></div><Switch label="Skip Windows effects" on={c.rawMode} change={(v) => hush.setDevices({ rawMode: v })} /></div>
  </section>
  <section><h2><Badge dark mark={['square', 'two']} icon="export" size={36} />Where your voice goes</h2>
    <div class="set"><h3>Send to</h3><Select label="Send to" value={c.output} options={outputs()} change={pickOutput} /></div>
    <div class="set"><h3>Hush microphone</h3><Setup always /></div>
    <div class="set"><h3>Safety buffer</h3><Slider p={{ key: 'b', label: 'Safety buffer', help: '', min: 5, max: 100, step: 1, unit: 'ms' }} value={c.buffer} reset={20} change={(v) => hush.setDevices({ buffer: v })} /><p>Raise this if you hear crackling. Lower means less delay.</p></div>
  </section>
  <section><h2><Badge dark mark={['cookie', 'three']} icon="headphones" size={36} />Hearing yourself</h2>
    <div class="set"><h3>Headphones</h3><Select label="Headphones" value={c.monitor} options={play(c.monitor)} change={(v) => hush.setDevices({ monitor: v })} /></div>
    <div class="set"><h3>Volume</h3><Slider p={{ key: 'm', label: 'Volume', help: '', min: -40, max: 12, step: 1, unit: 'dB' }} value={c.monitorGain} reset={-6} change={(v) => hush.setDevices({ monitorGain: v })} /></div>
  </section>
  <section><h2><Badge dark mark={['clover', 'four']} icon="speaker-high" size={36} />Speakers to cancel</h2>
    <div class="set"><h3>Speakers</h3><Select label="Speakers to cancel" value={c.reference} options={play(c.reference)} change={(v) => hush.setDevices({ reference: v })} /><p>Speaker echo removal takes what plays here out of your mic.</p></div>
    <button class="btn" type="button" onclick={() => invoke('open_windows', { page: 'sound' })}>Open Windows sound settings</button>
  </section>
{:else if hush.tab === 'keys'}
  <section><h2><Badge dark mark={['circle', 'one']} icon="megaphone-simple" size={36} />Talking</h2>
    <div class="set"><h3>Your mic is</h3><Choice label="Your mic is" value={p.talk} options={[{ value: 'open', label: 'Always on' }, { value: 'talk', label: 'Push to talk' }, { value: 'mute', label: 'Push to mute' }]} change={(v) => hush.setPrefs({ talk: v as any })} /></div>
    {#if p.talk !== 'open'}
      <div class="set line"><h3>{p.talk === 'talk' ? 'Hold to talk' : 'Hold to mute'}</h3><Keys single label={p.talk === 'talk' ? 'Hold to talk' : 'Hold to mute'} value={p.talkKey} change={(v) => hush.setPrefs({ talkKey: v })} /></div>
    {/if}
    {#if p.talk === 'talk'}<div class="set"><h3>Stay open after letting go</h3><Slider p={{ key: 't', label: 'Stay open after letting go', help: '', min: 0, max: 1000, step: 10, unit: 'ms' }} value={p.talkRelease} reset={200} change={(v) => hush.setPrefs({ talkRelease: v })} /></div>{/if}
    <div class="set line"><h3>Warn me when I talk while muted</h3><Switch label="Warn me when I talk while muted" on={p.remind} change={(v) => hush.setPrefs({ remind: v })} /></div>
    <div class="set line"><div><h3>Sound when I mute or unmute</h3><p>Only you hear it.</p></div><Switch label="Sound when I mute or unmute" on={p.cues} change={(v) => hush.setPrefs({ cues: v })} /></div>
  </section>
  <section><h2><Badge dark mark={['square', 'two']} icon="keyboard" size={36} />Shortcuts</h2>
    {#each binds as [k, label] (k)}<div class="set line"><h3>{label}</h3><Keys {label} value={p[k]} change={(v) => hush.setPrefs({ [k]: v })} /></div>{/each}
  </section>
  <section><h2><Badge dark mark={['cookie', 'three']} icon="squares-four" size={36} />Stream Deck</h2>
    <div class="set line deck"><p>{hush.live.deck === 'connected' ? 'Connected. Drag buttons from the Hush group in the Stream Deck app.' : hush.live.deck === 'ready' ? 'Puts shortcuts, sounds and presets on your Stream Deck.' : 'Install the Stream Deck app from Elgato first, then restart Hush.'}</p>
      {#if hush.live.deck !== 'noApp'}<button class={['btn', { main: hush.live.deck === 'ready' }]} type="button" onclick={() => invoke('add_stream_deck').then(() => hush.say('Say yes to Hush in the Stream Deck window.'), (e) => hush.say(String(e)))}>{hush.live.deck === 'connected' ? 'Install again' : 'Add to Stream Deck'}</button>{/if}</div>
  </section>
{:else}
  <section id="updates"><h2><Badge dark mark={['circle', 'one']} icon="arrow-circle-up" size={36} />Updates</h2>
    {#if u.version}
      <div class="set line"><div><h3>Hush {u.version} is ready</h3><p role="status">{u.state === 'loading' ? 'Downloading. Your mic keeps working.' : u.state === 'installing' ? 'Installing. Hush opens again by itself.' : `You have ${hush.version}. Hush closes for a few seconds to update, and your mic pauses.${hush.files.length ? ' It also empties the list on the Files page, so save those first.' : ''}`}</p></div>
        <button class="btn main" type="button" disabled={busy} onclick={() => invoke('update_install')}>{busy ? `${Math.round(u.progress * 100)}%` : 'Update and restart'}</button></div>
      {#if news.length}<div class="set"><h3>What is new</h3><ul>{#each news as n (n)}<li>{n}</li>{/each}</ul></div>{/if}
    {:else}
      <div class="set line"><div><h3>Hush {hush.version}</h3><p role="status">{u.state === 'checking' ? 'Looking for a newer version.' : u.state === 'current' ? 'This is the newest version.' : ''}</p></div>
        <button class="btn" type="button" disabled={u.state === 'checking'} onclick={() => invoke('update_check')}>Check now</button></div>
    {/if}
    {#if u.error}<p class="wrong" role="alert">{u.error}</p>{/if}
    <div class="set line"><h3>Look for updates by itself</h3><Switch label="Look for updates by itself" on={p.updates} change={(v) => hush.setPrefs({ updates: v })} /></div>
  </section>
  <section><h2><Badge dark mark={['square', 'two']} icon="power" size={36} />Starting and closing</h2>
    <div class="set line"><h3>Start with Windows</h3><Switch label="Start with Windows" on={hush.autostart} change={(v) => hush.setAutostart(v)} /></div>
    <div class="set line"><h3>Start in the tray</h3><Switch label="Start in the tray" on={p.startHidden} change={(v) => hush.setPrefs({ startHidden: v })} /></div>
    <div class="set line"><h3>Keep running when closed</h3><Switch label="Keep running when closed" on={p.closeToTray} change={(v) => hush.setPrefs({ closeToTray: v })} /></div>
  </section>
  <section><h2><Badge dark mark={['cookie', 'three']} icon="palette" size={36} />Looks</h2>
    <div class="set"><Themes /></div>
    <div class="set line"><h3>Panels</h3><Choice label="Panels" value={p.theme} options={[{ value: 'system', label: 'Same as Windows' }, { value: 'dark', label: 'Dark' }, { value: 'light', label: 'Light' }]} change={(v) => hush.setPrefs({ theme: v as any })} /></div>
  </section>
  <section><h2><Badge dark mark={['clover', 'four']} icon="user-sound" size={36} />Your voice</h2>
    <div class="set line"><div><h3>Forget what Hush learned</h3><p>For when someone else uses this mic.</p></div><button class="btn" type="button" onclick={() => { invoke('forget_voice'); hush.say('Forgotten. Hush relearns your voice as you talk.'); }}>Forget</button></div>
  </section>
  <section><h2><Badge dark mark={['circle', 'one']} icon="plug" size={36} />Scripts and programs</h2>
    <div class="set line"><div><h3>Let programs use Hush</h3><p>They can see your camera, draw on it and change settings.</p></div><Switch label="Let programs use Hush" on={p.tools} change={(v) => hush.setPrefs({ tools: v })} /></div>
    {#if p.tools && hush.cam.tools.length}<div class="set" role="status">{#each hush.cam.tools as t (t.name)}<p>{doing(t)}.</p>{/each}</div>{/if}
  </section>
{/if}
</div></div>{/key}</div>
<style>
  .page { height: 100%; display: flex; flex-direction: column; } header { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 28px; padding: 12px 12px 10px 6px; } header h2 { font-size: 26px; font-weight: 760; letter-spacing: -0.025em; } [role='tablist'] { display: flex; gap: 4px; } [role='tab'] { background: none; color: var(--ink); } [aria-selected='true'], [aria-selected='true']:hover:not(:disabled) { background: var(--panel); color: #fff; }
  .scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 14px 12px 24px 6px; container-type: inline-size; } .cols { columns: 2; column-gap: 56px; max-width: 1120px; }
  section { break-inside: avoid; margin-bottom: 22px; } section h2 { display: flex; align-items: center; gap: 11px; margin-bottom: 14px; }
  .set { margin-bottom: 18px; } .set :global(.select) { display: flex; margin: 6px 0; } .set :global(.select select) { width: 100%; } .set > :global(.choice) { margin: 6px 0; } .line > :global(.choice) { margin: 0; } h3 { font-weight: 620; }
  .set > :global(.strip) { margin-top: 6px; } section > .btn, section > p { margin-bottom: 18px; } .line { display: flex; align-items: center; justify-content: space-between; gap: 20px; } p { color: var(--soft); font-size: 13.5px; text-wrap: pretty; } .deck p { font-size: 14px; } .line > .btn { flex: none; } ul { display: grid; gap: 6px; margin-top: 6px; padding-left: 18px; color: var(--soft); font-size: 13.5px; } .wrong { margin-bottom: 18px; color: var(--bad); }
  @container (max-width: 760px) { .cols { columns: 1; max-width: 640px; } }
</style>
