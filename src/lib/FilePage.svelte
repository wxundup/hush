<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { getCurrentWebview } from '@tauri-apps/api/webview'; import { open, save } from '@tauri-apps/plugin-dialog';
  import Badge from './Badge.svelte'; import Choice from './Choice.svelte'; import Details from './Details.svelte'; import Icon from './Icon.svelte'; import Mixer from './Mixer.svelte'; import { byId } from './schema'; import { begin, clock } from './draw'; import { hush } from './state.svelte';
  const kinds = ['mp3', 'wav', 'ogg', 'opus', 'flac', 'm4a', 'aac', 'aif', 'aiff', 'mp4', 'mov', 'mkv', 'webm'], BAR = 5;
  let over = $state(false), canvas = $state<HTMLCanvasElement>(), w = $state(0), drag = $state<number | null>(null), saving = $state('');
  let wave = $state.raw<{ raw: number[]; clean: number[]; done: number } | null>(null), shown = '';
  const i = $derived(hush.item), p = $derived(hush.frame?.files), at = $derived(drag ?? (p?.id === hush.file ? p.at : 0));
  $effect(() => { const off = getCurrentWebview().onDragDropEvent(({ payload: e }) => { over = e.type === 'enter' || e.type === 'over'; if (e.type === 'drop') hush.addFiles(e.paths); }); return () => { off.then((f) => f()); }; });
  $effect(() => {
    const id = hush.file, n = Math.floor(w / BAR); if (id !== shown) { wave = null; shown = id; }
    // Reading these makes the waveform follow the cleaning.
    i?.progress; i?.tunes; if (!i || !n || i.state === 'loading' || i.state === 'failed') return;
    invoke<typeof wave>('file_wave', { id, n }).then((v) => { if (id === hush.file) wave = v; });
  });
  $effect(() => {
    hush.prefs.theme; if (!canvas || !w) return; const { g, h, p } = begin(canvas), lane = h / 2; if (!wave || !i) return;
    const size = (v: number) => Math.max(1, Math.pow(Math.max(0, ((v > 1e-5 ? 20 * Math.log10(v) : -100) + 60) / 60), 1.5) * (lane - 14)), n = wave.raw.length;
    const bar = (k: number, y: number, v: number) => { g.beginPath(); g.roundRect(k * BAR, y - v / 2, BAR - 2, v, 2); g.fill(); };
    for (let k = 0; k < n; k++) {
      const a = size(wave.raw[k]), b = size(wave.clean[k]);
      g.fillStyle = wave.raw[k] > 0.985 ? p.bad : p.noise; bar(k, lane / 2, a);
      g.fillStyle = k / n < wave.done ? p.voice : p.track; bar(k, lane * 1.5, b);
    }
    g.fillStyle = p.ink; g.fillRect(Math.min(w - 2, (at / i.seconds) * n * BAR), 0, 2, h);
  });
  async function add() { const f = await open({ multiple: true, filters: [{ name: 'Audio and video', extensions: kinds }] }); if (f) hush.addFiles(f); }
  const seek = (v: number) => i && invoke('file_seek', { at: Math.min(i.seconds, Math.max(0, v)) });
  const spot = (e: PointerEvent) => Math.min(1, Math.max(0, e.offsetX / w)) * (i?.seconds ?? 0);
  function key(e: KeyboardEvent) { const d = { ArrowRight: 5, ArrowLeft: -5, PageUp: 30, PageDown: -30 }[e.key]; if (d) seek(at + d); else if (e.key === 'Home') seek(0); else return; e.preventDefault(); }
  function space(e: KeyboardEvent) { if (e.key !== ' ' || !i?.report || (e.target as HTMLElement).closest('button, input, select')) return; e.preventDefault(); hush.playFile(!p?.on); }
  async function store() {
    if (!i || saving) return; const id = i.id, name = i.name.replace(/\.[^.]+$/, '');
    const path = await save({ defaultPath: `${name} (clean).wav`, filters: [{ name: 'WAV, full quality', extensions: ['wav'] }, { name: 'MP3', extensions: ['mp3'] }, { name: 'M4A', extensions: ['m4a'] }] }); if (!path) return;
    saving = id; try { await invoke('file_save', { id, path }); hush.say(`Saved ${path.split(/[\\/]/).pop()}.`); } catch (e) { hush.say(String(e)); } saving = '';
  }
  async function storeAll() {
    const dir = await open({ directory: true, title: 'Where should the cleaned files go?' }); if (!dir || saving) return;
    saving = 'all'; const [n, wrong] = await invoke<[number, string[]]>('files_save', { dir }); saving = ''; hush.say(wrong.length ? `Saved ${n}. ${wrong[0]}` : `Saved ${n} cleaned files.`);
  }
</script>
<svelte:window onkeydown={space} />
{#if !hush.files.length}
  <div class={["empty", { over }]}><div><span class="big"><Badge dark mark={['circle', 'one']} icon="file-audio" size={104} /></span><h2>{over ? 'Let go to clean them' : 'Drop a recording here'}</h2>
    <p>Audio or video, up to 4 hours each. Your original stays as it is.</p>
    <button class="btn main" type="button" onclick={add}><Icon name="plus" size={18} />Add files</button></div></div>
{:else}
<div class="split"><section class={['left', { over }]} aria-label="Files"><div class="stage">
  <div class="files"><ul>{#each hush.files as f (f.id)}<li class={{ sel: f.id === hush.file }}><button class="pick" type="button" aria-current={f.id === hush.file} title={f.name} onclick={() => hush.choose(f.id)}><span class="name">{f.name}</span><span class={['state', { bad: f.state === 'failed' }]}>{f.state === 'failed' ? 'Failed' : f.state === 'done' ? clock(f.seconds) : `${Math.round(f.progress * 100)}%`}</span></button>
      <button class="drop" type="button" title="Take off the list" aria-label="Take {f.name} off the list" onclick={() => hush.removeFile(f.id)}><Icon name="x" size={14} /></button></li>{/each}</ul>
    <button class="btn" type="button" onclick={add}><Icon name="plus" size={18} />Add files</button></div>
  <div class="lanes deep"><div class="names"><span>Original</span><span>Clean{#if i?.state === 'cleaning'}<small>{Math.round(i.progress * 100)}%</small>{/if}</span></div><div class="wave" bind:clientWidth={w}><canvas bind:this={canvas} aria-hidden="true"></canvas>
    {#if i?.state === 'failed'}<div class="over-wave"><Icon name="warning" /><span>{i.error}</span></div>
    {:else if i && !i.report}<div class="over-wave" role="status">Opening, {Math.round(i.progress * 100)}%</div>
    {:else if i}<div class="seek" role="slider" tabindex="0" aria-label="Position in the file" aria-valuemin="0" aria-valuemax={Math.round(i.seconds)} aria-valuenow={Math.round(at)} aria-valuetext="{clock(at)} of {clock(i.seconds)}" onkeydown={key}
      onpointerdown={(e) => { if (e.button) return; e.currentTarget.setPointerCapture(e.pointerId); drag = spot(e); }} onpointermove={(e) => { if (drag !== null) drag = spot(e); }} onpointerup={async (e) => { if (drag === null) return; await seek(spot(e)); setTimeout(() => (drag = null), 60); }} onpointercancel={() => (drag = null)}></div>{/if}</div></div>
    <div class="tools">
    <button class="btn play" type="button" disabled={!i?.report} title="Play or pause (Space)" onclick={() => hush.playFile(!p?.on)}><Icon name={p?.on ? 'pause' : 'play'} size={18} />{p?.on ? 'Pause' : 'Play'}</button>
    <Choice label="What you hear" value={p?.original ? 'original' : 'clean'} options={[{ value: 'original', label: 'Original' }, { value: 'clean', label: 'Clean' }]} change={(v) => invoke('file_original', { on: v === 'original' })} />
    {#if i?.report}<span class="time">{clock(at)} of {clock(i.seconds)}</span>{:else}<span class="time"></span>{/if}
    {#if hush.files.length > 1}<button class="btn" type="button" disabled={!!saving} title="Saves every file as WAV into one folder" onclick={storeAll}>{saving === 'all' ? 'Saving all' : 'Save all'}</button>{/if}
    <button class="btn main" type="button" disabled={!i?.report || !!saving} title="WAV, MP3 or M4A" onclick={store}><Icon name="export" size={18} />{saving === i?.id && i.state === 'cleaning' ? `Cleaning, ${Math.round(i.progress * 100)}%` : saving === i?.id ? 'Saving' : 'Save'}</button>
  </div></div>
  <div class="detail fade">{#if i?.report && byId[hush.selected]}<button class="btn plain back" type="button" onclick={() => (hush.selected = '')}><Icon name="arrow-left" size={18} />What Hush heard</button>{#key hush.selected}<Details f={byId[hush.selected]} />{/key}{:else}<div class="heard">
    {#if i?.state === 'failed'}<h2>Hush could not open this file</h2><p>{i.error}</p>
    {:else if !i?.report}<h2>Listening to the file</h2>
    {:else}<h2>What Hush heard</h2>
      <ul class="notes">{#each i.report.notes as n (n.id + n.text)}<li class={{ bad: n.level === 2, good: n.level === 0 }}><Icon name={n.level === 0 ? 'check' : 'warning'} size={18} />{#if byId[n.id]}<button type="button" onclick={() => hush.open(n.id)}>{n.text}</button>{:else}<span>{n.text}</span>{/if}</li>{/each}</ul>
      <button class="btn" type="button" title="Throws away your changes to this file. Ctrl+Z brings them back." onclick={() => hush.tuneFile()}><Icon name="magic-wand" size={18} />Tune to this file again</button>{/if}
  </div>{/if}</div>
</section><aside class="deep" aria-label="Sound settings" inert={!i?.report}><Mixer /></aside></div>
{/if}
<style>
  .empty { height: 100%; display: grid; place-content: center; text-align: center; } .empty.over, .left.over { outline: 2px dashed var(--ink); outline-offset: -4px; border-radius: 24px; } .empty > div { max-width: 460px; } .big { display: grid; justify-items: center; margin-bottom: 18px; } .empty h2 { font-size: 28px; font-weight: 760; letter-spacing: -0.025em; } .empty p { margin: 8px 0 20px; color: var(--soft); text-wrap: pretty; }
  aside[inert] { opacity: 0.5; } .stage { display: flex; flex-direction: column; gap: 12px; }
  .files { display: flex; align-items: flex-start; gap: 12px; } .files > .btn { flex: none; } ul { flex: 1; display: grid; gap: 2px; min-width: 0; max-height: 114px; margin: 0; padding: 0; list-style: none; overflow-y: auto; }
  .files li { display: flex; align-items: center; border-radius: 11px; } .files li:hover { background: color-mix(in oklab, var(--raised) 55%, transparent); } .files .sel, .files .sel:hover { background: var(--raised); }
  .pick { flex: 1; display: flex; align-items: center; gap: 8px; min-width: 0; height: 36px; padding: 0 4px 0 12px; border: 0; border-radius: 7px; background: none; color: inherit; font: inherit; text-align: left; } .name { flex: 1; overflow: hidden; font-weight: 560; text-overflow: ellipsis; white-space: nowrap; } .state { color: var(--soft); font-size: 13.5px; } .bad { color: var(--bad); }
  .drop { display: grid; place-items: center; width: 34px; height: 36px; padding: 0; border: 0; border-radius: 7px; background: none; color: var(--faint); } .drop:hover { color: var(--ink); }
  .lanes { display: grid; grid-template-columns: 64px minmax(0, 1fr); gap: 8px; padding-left: 18px; border-radius: 24px; overflow: hidden; } .names { display: grid; grid-template-rows: 1fr 1fr; align-items: center; color: var(--soft); } small { display: block; font-size: 13px; }
  .wave { position: relative; height: clamp(128px, 23vh, 220px); overflow: hidden; } canvas { width: 100%; height: 100%; display: block; } .seek { position: absolute; inset: 0; cursor: text; touch-action: none; } .seek:focus-visible { outline-offset: -2px; border-radius: 8px; }
  .over-wave { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; gap: 10px; padding: 0 16px; background: var(--bg); color: var(--soft); } .over-wave :global(.icon) { color: var(--bad); }
  .tools { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; } .play { width: 96px; } .time { margin: 0 auto 0 8px; color: var(--soft); white-space: nowrap; }
  .back { margin: 0 0 8px -8px; } .heard { padding: 6px 4px 20px; } .heard p { max-width: 62ch; margin: 6px 0 14px; color: var(--soft); text-wrap: pretty; } .notes { gap: 10px; max-height: none; margin: 14px 0; overflow: visible; } .notes li { display: flex; gap: 10px; } .notes li :global(.icon) { margin-top: 2px; color: var(--ink); } .notes .good :global(.icon) { color: var(--faint); } .notes .bad { color: inherit; } .notes .bad :global(.icon) { color: var(--bad); }
  .notes button { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; } .notes button:hover { text-decoration: underline; text-underline-offset: 3px; }
</style>
