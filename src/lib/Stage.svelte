<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { save } from '@tauri-apps/plugin-dialog';
  import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import Select from './Select.svelte';
  import { begin } from './draw'; import { inputs, outputs, pickOutput } from './devices'; import { hush } from './state.svelte'; import { pretty } from './keys';
  let canvas = $state<HTMLCanvasElement>()!; let w = $state(0);
  const f = $derived(hush.frame); const st = $derived(hush.live.status);
  const busy = $derived(hush.check.phase === 'quiet' || hush.check.phase === 'talk' || hush.check.phase === 'working');
  const db = (v: number) => (v > 1e-5 ? 20 * Math.log10(v) : -100);
  const inLevel = $derived.by(() => { hush.frame; let m = 0; for (const s of hush.steps.slice(-50)) m = Math.max(m, s[0]); return db(m); });
  const PER = 4, BAR = 4;
  $effect(() => {
    hush.frame; if (!canvas || !w) return;
    const { g, h, p } = begin(canvas), n = Math.floor(w / BAR), lane = h / 2;
    const steps = hush.steps, first = hush.total - steps.length, last = Math.floor(hush.total / PER);
    const size = (v: number) => Math.max(1, Math.pow(Math.max(0, (db(v) + 60) / 60), 1.5) * (lane - 14));
    for (let i = 0; i < n; i++) {
      const at = (last - i) * PER - first; let a = 0, b = 0;
      for (let k = at; k < at + PER; k++) if (steps[k]) { a = Math.max(a, steps[k][0]); b = Math.max(b, steps[k][1]); }
      const x = w - (i + 1) * BAR, ha = size(a), hb = size(b);
      g.fillStyle = a > 0.985 ? p.bad : p.noise; g.fillRect(x, lane / 2 - ha / 2, BAR - 1, ha);
      g.fillStyle = hush.live.mute || hush.frame?.held ? p.track : p.voice; g.fillRect(x, lane * 1.5 - hb / 2, BAR - 1, hb);
    }
  });
  const problem = $derived(st.error ? st.error : f?.silent ? 'This mic is sending pure silence. It may be muted on the device or in Windows.' : null);
  const blocked = $derived(!!st.error?.includes('blocking'));
  const pick = $derived(st.output === 'hush' && hush.live.driver !== 'attached' ? '' : st.output === 'hush' ? 'Microphone (Hush)' : st.micName);
  async function toFile() {
    const path = await save({ defaultPath: 'Hush test.wav', filters: [{ name: 'WAV audio', extensions: ['wav'] }] }); if (!path) return;
    try { await invoke('export_take', { path }); hush.say('Saved the cleaned recording, with the original next to it.'); } catch (e) { hush.say(String(e)); }
  }
  async function stop() { const s = await invoke<number>('stop_record'); if (s > 0.3) { hush.original(false); hush.listen('take'); } }
</script>
<section class="stage" aria-label="Live microphone">
  <div class="devices">
    <div class="lane"><Icon name="microphone" /><Select label="Microphone to clean" value={hush.chosen.input} options={inputs()} change={(v) => hush.setDevices({ input: v })} /></div>
    <div class="lane"><Icon name="waveform" /><Select label="Where the clean voice goes" value={hush.chosen.output} options={outputs()} change={pickOutput} /></div>
  </div>
  <div class="wave" bind:clientWidth={w}><canvas bind:this={canvas} aria-hidden="true"></canvas>
    {#if problem}<div class="problem" role="alert"><Icon name="warning" /><span>{problem}</span>
      {#if st.error}<button class="btn" type="button" onclick={() => invoke('reconnect')}>Try again</button>{/if}
      {#if blocked || !st.error}<button class="btn" type="button" onclick={() => invoke('open_windows', { page: blocked ? 'privacy' : 'sound' })}>{blocked ? 'Open privacy settings' : 'Windows sound settings'}</button>{/if}</div>{/if}
  </div>
  <dl>
    <div><dt>In</dt><dd class={{ hot: inLevel > -0.5 }}>{inLevel < -70 ? 'Silent' : `${inLevel.toFixed(0).replace('-', '\u2212')} dB`}</dd></div>
    <div><dt>Out</dt><dd>{hush.live.mute ? 'Muted' : f?.held ? (hush.prefs.talk === 'talk' ? 'Waiting' : 'Held') : !f || f.read.lufs < -60 ? 'Silent' : `${f.read.lufs.toFixed(0).replace('-', '\u2212')} LUFS`}</dd></div>
  </dl>
  <div class="tools">
    <button class="btn main" type="button" disabled={busy || !st.running} onclick={() => hush.startCheck()}>Tune to my mic</button>
    {#if f?.recording && !busy}<button class="btn rec" type="button" onclick={stop}><Icon name="stop" size={18} />Stop, {f.takeLen.toFixed(0)} s</button>
    {:else}<button class="btn" type="button" disabled={busy || !st.running} title="Records up to 30 seconds. Nothing is saved to disk." onclick={() => invoke('record')}><Icon name="record" size={18} />Record a test</button>{/if}
    {#if f && f.takeLen > 0 && !f.recording}
      <button class="btn" type="button" title="Loops, so you can change settings while it plays" onclick={() => hush.listen(f.listen === 'take' ? 'off' : 'take')}><Icon name={f.listen === 'take' ? 'stop' : 'play'} size={18} />{f.listen === 'take' ? 'Stop' : 'Play test'}</button>
      <button class="btn icon plain" type="button" title="Save the test as a sound file" aria-label="Save the test as a sound file" onclick={toFile}><Icon name="export" size={18} /></button>
    {/if}
    <button class={['btn', { lit: f?.listen === 'live' }]} type="button" aria-pressed={f?.listen === 'live'} disabled={busy || !st.running} title="Hear yourself live. Use headphones." onclick={() => hush.listen(f?.listen === 'live' ? 'off' : 'live')}><Icon name="headphones" size={18} />Hear myself</button>
    {#if f && f.listen !== 'off'}<Choice label="What you hear" value={f.original ? 'original' : 'clean'} options={[{ value: 'original', label: 'Original' }, { value: 'clean', label: 'Clean' }]} change={(v) => hush.original(v === 'original')} />{/if}
    <span class="info">{#if st.notice}{st.notice}{:else if st.error}{:else if f?.held && hush.prefs.talk === 'talk'}{hush.prefs.talkKey ? `Hold ${pretty(hush.prefs.talkKey)} to talk` : hush.live.deck === 'connected' ? 'Hold your Stream Deck button to talk' : 'Set a push to talk key in Settings'}{:else if pick}In Discord or your game, pick “{pick}”{:else if st.outputName && st.output !== 'hush'}Your clean voice plays out loud on this device{/if}</span>
    {#if f && st.running}<span class="delay" title="Time from your mouth to the app that is listening{f.gaps ? `. ${f.gaps} dropouts so far` : ''}">{f.latencyMs.toFixed(0)} ms delay</span>{/if}
  </div>
</section>
<style>
  .stage { display: grid; grid-template-columns: 250px minmax(0, 1fr) 76px; gap: 0 16px; padding: 4px 20px 16px; }
  .devices { display: grid; grid-template-rows: 1fr 1fr; } .lane { display: flex; align-items: center; gap: 10px; color: var(--soft); min-width: 0; } .lane :global(.select) { flex: 1; } .lane :global(select) { width: 100%; }
  .wave { position: relative; height: 144px; } canvas { width: 100%; height: 100%; display: block; }
  .problem { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; gap: 12px; padding: 0 16px; border-radius: 8px; background: color-mix(in srgb, var(--bad-soft) 94%, transparent); font-weight: 550; } .problem :global(.icon) { color: var(--bad); }
  dl { display: grid; grid-template-rows: 1fr 1fr; margin: 0; } dl div { align-self: center; } dt { color: var(--soft); font-size: 13px; } dd { margin: 0; font-weight: 650; white-space: nowrap; } .hot { color: var(--bad); }
  .tools { grid-column: 1 / -1; display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .rec { border-color: var(--bad); color: var(--bad); } .lit { border-color: var(--voice); color: var(--voice); }
  .info { flex: 1; min-width: 0; margin-left: 8px; color: var(--soft); text-align: right; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .delay { margin-left: 12px; color: var(--soft); white-space: nowrap; }
  @media (max-width: 1040px) { .stage { grid-template-columns: 210px minmax(0, 1fr) 76px; } }
</style>
