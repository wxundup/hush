<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { getCurrentWebview } from '@tauri-apps/api/webview'; import { open, save } from '@tauri-apps/plugin-dialog';
  import Choice from './Choice.svelte'; import Icon from './Icon.svelte'; import { begin, clock } from './draw'; import { hush } from './state.svelte';
  const kinds = ['mp3', 'wav', 'ogg', 'opus', 'flac', 'm4a', 'aac', 'aif', 'aiff', 'mp4', 'mov', 'mkv', 'webm'], BAR = 4;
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
    for (let k = 0; k < n; k++) {
      const a = size(wave.raw[k]), b = size(wave.clean[k]);
      g.fillStyle = wave.raw[k] > 0.985 ? p.bad : p.noise; g.fillRect(k * BAR, lane / 2 - a / 2, BAR - 1, a);
      g.fillStyle = k / n < wave.done ? p.voice : p.track; g.fillRect(k * BAR, lane * 1.5 - b / 2, BAR - 1, b);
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
  <div class={['empty', { over }]}><h2>{over ? 'Let go to clean them' : 'Drop a recording here to clean it'}</h2>
    <p>Voice messages, podcasts, lectures or videos, up to 4 hours each. Everything happens on this PC, and your original stays as it is.</p>
    <button class="btn main" type="button" onclick={add}><Icon name="plus" size={18} />Add files</button></div>
{:else}
<section class={['stage', { over }]} aria-label="Files">
  <div class="files"><ul>{#each hush.files as f (f.id)}<li class={{ sel: f.id === hush.file }}><button class="pick" type="button" aria-current={f.id === hush.file} title={f.name} onclick={() => hush.choose(f.id)}><span class="name">{f.name}</span><span class={['state', { bad: f.state === 'failed' }]}>{f.state === 'failed' ? 'Failed' : f.state === 'done' ? clock(f.seconds) : `${Math.round(f.progress * 100)}%`}</span></button>
      <button class="drop" type="button" title="Take off the list" aria-label="Take {f.name} off the list" onclick={() => hush.removeFile(f.id)}><Icon name="x" size={14} /></button></li>{/each}</ul>
    <button class="btn" type="button" onclick={add}><Icon name="plus" size={18} />Add files</button></div>
  <div class="wave" bind:clientWidth={w}><canvas bind:this={canvas} aria-hidden="true"></canvas>
    {#if i?.state === 'failed'}<div class="over-wave"><Icon name="warning" /><span>{i.error}</span></div>
    {:else if i && !i.report}<div class="over-wave" role="status">Opening, {Math.round(i.progress * 100)}%</div>
    {:else if i}<div class="seek" role="slider" tabindex="0" aria-label="Position in the file" aria-valuemin="0" aria-valuemax={Math.round(i.seconds)} aria-valuenow={Math.round(at)} aria-valuetext="{clock(at)} of {clock(i.seconds)}" onkeydown={key}
      onpointerdown={(e) => { if (e.button) return; e.currentTarget.setPointerCapture(e.pointerId); drag = spot(e); }} onpointermove={(e) => { if (drag !== null) drag = spot(e); }} onpointerup={async (e) => { if (drag === null) return; await seek(spot(e)); setTimeout(() => (drag = null), 60); }} onpointercancel={() => (drag = null)}></div>{/if}</div>
  <dl><div><dt>Original</dt><dd>{i?.report ? clock(i.seconds) : ''}</dd></div><div><dt>Clean</dt><dd>{i?.state === 'done' ? 'Ready' : i?.state === 'cleaning' ? `${Math.round(i.progress * 100)}%` : ''}</dd></div></dl>
  <div class="tools">
    <button class="btn play" type="button" disabled={!i?.report} title="Play or pause (Space)" onclick={() => hush.playFile(!p?.on)}><Icon name={p?.on ? 'pause' : 'play'} size={18} />{p?.on ? 'Pause' : 'Play'}</button>
    <Choice label="What you hear" value={p?.original ? 'original' : 'clean'} options={[{ value: 'original', label: 'Original' }, { value: 'clean', label: 'Clean' }]} change={(v) => invoke('file_original', { on: v === 'original' })} />
    {#if i?.report}<span class="time">{clock(at)} of {clock(i.seconds)}</span>{/if}
    <button class="btn plain check" type="button" aria-pressed={hush.selected === 'check'} disabled={!i?.report} onclick={() => hush.open('check')}>What Hush heard</button>
    {#if hush.files.length > 1}<button class="btn" type="button" disabled={!!saving} title="Saves every file as WAV into one folder" onclick={storeAll}>{saving === 'all' ? 'Saving all' : 'Save all'}</button>{/if}
    <button class="btn main" type="button" disabled={!i?.report || !!saving} title="WAV, MP3 or M4A" onclick={store}><Icon name="export" size={18} />{saving === i?.id && i.state === 'cleaning' ? `Cleaning, ${Math.round(i.progress * 100)}%` : saving === i?.id ? 'Saving' : 'Save'}</button>
  </div>
</section>
{/if}
<style>
  .empty { display: grid; align-content: center; justify-items: center; gap: 8px; height: calc(100% - 40px); margin: 20px; border: 1.5px dashed var(--line); border-radius: 12px; text-align: center; } .empty p { max-width: 52ch; margin-bottom: 12px; color: var(--soft); text-wrap: balance; }
  .over { background: var(--voice-soft); }
  .stage { display: grid; grid-template-columns: 250px minmax(0, 1fr) 76px; gap: 0 16px; padding: 4px 20px 16px; }
  .files { display: flex; flex-direction: column; gap: 6px; height: 144px; min-height: 0; } .files > .btn { flex: none; } ul { flex: 1; min-height: 0; margin: 0; padding: 0; list-style: none; overflow-y: auto; }
  li { display: flex; align-items: center; border-radius: 8px; } li:hover { background: var(--panel); } .sel, .sel:hover { background: var(--raised); }
  .pick { flex: 1; display: flex; align-items: center; gap: 8px; min-width: 0; height: 34px; padding: 0 4px 0 10px; border: 0; background: none; color: inherit; font: inherit; text-align: left; } .name { flex: 1; overflow: hidden; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; } .state { color: var(--soft); font-size: 13px; } .bad { color: var(--bad); }
  .drop { display: grid; place-items: center; width: 28px; height: 34px; padding: 0; border: 0; background: none; color: var(--faint); } .drop:hover { color: var(--ink); }
  .wave { position: relative; height: 144px; } canvas { width: 100%; height: 100%; display: block; } .seek { position: absolute; inset: 0; border-radius: 4px; cursor: text; touch-action: none; }
  .over-wave { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; gap: 10px; padding: 0 16px; border-radius: 8px; background: var(--well); color: var(--soft); font-weight: 550; } .over-wave :global(.icon) { color: var(--bad); }
  dl { display: grid; grid-template-rows: 1fr 1fr; margin: 0; } dl div { align-self: center; } dt { color: var(--soft); font-size: 13px; } dd { min-height: 1.45em; margin: 0; font-weight: 650; white-space: nowrap; }
  .tools { grid-column: 1 / -1; display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-top: 12px; } .play { width: 96px; } .time { margin-left: 8px; color: var(--soft); white-space: nowrap; } .check { margin-left: auto; }
  @media (max-width: 1040px) { .stage { grid-template-columns: 210px minmax(0, 1fr) 76px; } }
</style>
