<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { save } from '@tauri-apps/plugin-dialog';
  import Choice from './Choice.svelte'; import Details from './Details.svelte'; import Icon from './Icon.svelte'; import MicCheck from './MicCheck.svelte'; import Mixer from './Mixer.svelte'; import Monitor from './Monitor.svelte'; import Select from './Select.svelte'; import Setup from './Setup.svelte';
  import { inputs, outputs, pickOutput } from './devices'; import { byId } from './schema'; import { hush } from './state.svelte';
  const f = $derived(hush.frame), st = $derived(hush.live.status), phase = $derived(hush.check.phase), checking = $derived(phase !== 'idle' || (!hush.prefs.welcomed && !st.error)), busy = $derived(phase === 'quiet' || phase === 'talk' || phase === 'working');
  const problem = $derived(st.error ? st.error : f?.silent ? 'This mic is sending pure silence. It may be muted on the device or in Windows.' : null), blocked = $derived(!!st.error?.includes('blocking'));
  const pick = $derived(st.output === 'hush' && hush.live.driver !== 'attached' ? '' : st.output === 'hush' ? 'Microphone (Hush)' : st.micName);
  const level = $derived.by(() => { hush.frame; let m = 0; for (const s of hush.steps.slice(-50)) m = Math.max(m, s[0]); return m > 3e-4 ? 20 * Math.log10(m) : -100; });
  const num = (v: number, unit: string) => `${v.toFixed(0).replace('-', '\u2212')} ${unit}`;
  async function toFile() {
    const path = await save({ defaultPath: 'Hush test.wav', filters: [{ name: 'WAV audio', extensions: ['wav'] }] }); if (!path) return;
    try { await invoke('export_take', { path }); hush.say('Saved the cleaned recording, with the original next to it.'); } catch (e) { hush.say(String(e)); }
  }
  async function stop() { const s = await invoke<number>('stop_record'); if (s > 0.3) { hush.original(false); hush.listen('take'); } }
</script>
<div class="split">
  <section class="left" aria-label="Your voice">
    <Setup />
    <div class="way"><Select label="Microphone to clean" value={hush.chosen.input} options={inputs()} change={(v) => hush.setDevices({ input: v })} /><Icon name="arrow-right" size={18} /><Select label="Where the clean voice goes" value={hush.chosen.output} options={outputs()} change={pickOutput} /></div>
    <div class={['signal', problem ? 'broken' : 'deep']}>
      {#if problem}<div class="problem" role="alert"><p>{problem}</p>
        {#if st.error}<button class="btn" type="button" onclick={() => invoke('reconnect')}>Try again</button>{/if}
        {#if blocked || !st.error}<button class="btn" type="button" onclick={() => invoke('open_windows', { page: blocked ? 'privacy' : 'sound' })}>{blocked ? 'Open privacy settings' : 'Windows sound settings'}</button>{/if}</div>
      {:else}<div class="wave"><Monitor /></div>{/if}
      {#if !problem}<dl>
        <div><dt><i class="raw"></i>Your mic</dt><dd class={{ bad: level > -0.5 }}>{level < -70 ? 'Silent' : num(level, 'dB')}</dd></div>
        <div><dt><i class="clean"></i>Others hear</dt><dd class={{ bad: hush.live.mute }}>{hush.live.mute ? 'Muted' : f?.held ? 'Held' : !f || f.read.lufs < -60 ? 'Silent' : num(f.read.lufs, 'LUFS')}</dd></div>
        <div><dt>Noise removed</dt><dd>{f && hush.live.on && f.read.noise < -0.5 ? num(-f.read.noise, 'dB') : 'None'}</dd></div>
        <div title={f?.gaps ? `${f.gaps} dropouts so far` : 'Time from your mouth to the app that is listening'}><dt>Delay</dt><dd>{f && st.running ? num(f.latencyMs, 'ms') : 'None'}</dd></div>
      </dl>{/if}
    </div>
    <div class="tools">
      <button class={['btn', { lit: f?.listen === 'live' }]} type="button" aria-pressed={f?.listen === 'live'} disabled={busy || !st.running} title="Hear yourself live. Use headphones." onclick={() => hush.listen(f?.listen === 'live' ? 'off' : 'live')}><Icon name="headphones" size={18} />Hear myself</button>
      {#if f?.recording && !busy}<button class="btn hot" type="button" onclick={stop}><Icon name="stop" size={18} />Stop, {f.takeLen.toFixed(0)} s</button>
      {:else}<button class="btn" type="button" disabled={busy || !st.running} title="Records up to 30 seconds. Nothing is saved to disk." onclick={() => invoke('record')}><Icon name="record" size={18} />Record a test</button>{/if}
      {#if f && f.takeLen > 0 && !f.recording}<button class="btn" type="button" title="Loops, so you can change settings while it plays" onclick={() => hush.listen(f.listen === 'take' ? 'off' : 'take')}><Icon name={f.listen === 'take' ? 'stop' : 'play'} size={18} />{f.listen === 'take' ? 'Stop' : 'Play test'}</button>
        <button class="btn icon" type="button" title="Save the test as a sound file" aria-label="Save the test as a sound file" onclick={toFile}><Icon name="export" size={18} /></button>{/if}
      {#if f && f.listen !== 'off'}<Choice label="What you hear" value={f.original ? 'original' : 'clean'} options={[{ value: 'original', label: 'Original' }, { value: 'clean', label: 'Clean' }]} change={(v) => hush.original(v === 'original')} />{/if}
      <button class="btn" type="button" disabled={busy || !st.running} title="Listens to your room and your voice for 15 seconds, and sets everything to match" onclick={() => hush.startCheck()}><Icon name="magic-wand" size={18} />Tune to my mic</button>
    </div>
    {#if st.notice || (!problem && ((pick && !f?.usbStreaming) || (!pick && st.outputName && st.output !== 'hush')))}<p class="hint">{#if st.notice}{st.notice}{:else if pick}Pick “{pick}” as the microphone in Discord, OBS or your game.{:else}Your clean voice plays out loud on this device.{/if}</p>{/if}
    <div class="detail fade">{#if checking}<div class="check"><MicCheck /></div>{:else}{#key hush.selected}<Details f={byId[hush.selected] ?? byId.noise} />{/key}{/if}</div>
  </section>
  <aside class="deep" aria-label="Voice settings"><Mixer /></aside>
</div>
<style>
  .way { display: flex; align-items: center; gap: 10px; color: var(--soft); } .way > :global(.select) { flex: 1 1 0; } .way :global(select) { width: 100%; }
  .signal { display: grid; grid-template-rows: minmax(0, 1fr); grid-template-columns: minmax(0, 1fr) 176px; gap: 18px; flex: none; height: clamp(124px, 22vh, 230px); padding-right: 20px; border-radius: 24px; overflow: hidden; } .wave { min-width: 0; }
  .signal.broken { grid-template: auto / 1fr; height: auto; min-height: 112px; padding: 0; } .problem { display: flex; flex-wrap: wrap; align-content: center; align-items: center; gap: 10px; padding: 16px 20px; background: var(--bad-fill); color: #fff; } .problem p { flex: 1 1 200px; font-weight: 600; text-wrap: pretty; }
  dl { display: grid; align-content: center; gap: 9px; margin: 0; } dl div { display: flex; justify-content: space-between; gap: 8px; white-space: nowrap; } dt { display: flex; align-items: center; gap: 7px; color: var(--soft); } dd { margin: 0; font-weight: 660; } .bad { color: var(--bad); } i { width: 10px; height: 10px; border-radius: 50%; } .raw { background: var(--noise); } .clean { background: var(--voice); }
  .tools { display: flex; flex-wrap: wrap; gap: 8px; } .hint { margin-top: -4px; color: var(--soft); } .check { max-width: 620px; padding: 12px 4px 20px; }
  @media (max-width: 1000px) { .signal:not(.broken) { grid-template-columns: minmax(0, 1fr) 150px; gap: 12px; padding-right: 14px; } .tools :global(.icon) { display: none; } .tools .icon :global(.icon) { display: inline-grid; } .tools .btn:not(.icon) { padding: 0 9px; } dl { gap: 4px; font-size: 13.5px; } }
  @media (max-height: 680px) { .hint { display: none; } }
</style>
