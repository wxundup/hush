<script lang="ts">
  import { Channel, invoke } from '@tauri-apps/api/core';
  import Icon from './Icon.svelte'; import Select from './Select.svelte'; import { doing } from './look'; import { hush } from './state.svelte';
  let box = $state<HTMLElement>(), canvas = $state<HTMLCanvasElement>(), wipe = $state(0), drag = $state(false), seen = $state(false), busy = false;
  const c = $derived(hush.cam), s = $derived(c.status), live = $derived(s.phase === 'live' && !s.covered), blocked = $derived(!!s.error?.includes('blocking'));
  const cams = $derived([{ value: '', label: c.cameras.list[0] ? `Automatic, ${c.cameras.list[0].name}` : c.cameras.looked ? 'No camera found' : 'Looking for cameras' }, ...c.cameras.list.map((d) => ({ value: d.id, label: d.name })), ...(c.camera && !c.cameras.list.some((d) => d.id === c.camera) ? [{ value: c.camera, label: c.cameras.chosen?.name ?? 'Unplugged camera' }] : [])]);
  $effect(() => {
    const g = canvas!.getContext('bitmaprenderer')!, pipe = new Channel<ArrayBuffer>();
    // One picture at a time; if drawing falls behind, the newest waits and older ones are dropped.
    let next: ArrayBuffer | undefined;
    pipe.onmessage = async (b) => { next = b; if (busy) return; busy = true; while (next) { const n = next; next = undefined; try { const i = await createImageBitmap(new Blob([n], { type: 'image/jpeg' })); canvas!.width = i.width; canvas!.height = i.height; g.transferFromImageBitmap(i); seen = true; } catch { /* a torn picture is skipped */ } } busy = false; };
    invoke('camera_pipe', { pictures: pipe });
    return () => { invoke('camera_watch', { size: null, wipe: 0 }); };
  });
  // Renewed every second: a window that closes or freezes stops asking, and the camera light goes out.
  function ask() { if (!box || document.hidden) return; const w = Math.min(1600, Math.round(box.clientWidth * devicePixelRatio)); if (w) invoke('camera_watch', { size: [w, Math.round((w * 9) / 16)], wipe }); }
  $effect(() => { wipe; ask(); const t = setInterval(ask, 1000); return () => clearInterval(t); });
  $effect(() => { if (!live) seen = false; });
  const move = (e: PointerEvent) => { const r = box!.getBoundingClientRect(); wipe = Math.min(0.99, Math.max(0.01, (e.clientX - r.left) / r.width)); };
  const size = (w: number, h: number) => (h === 1080 || h === 720 || h === 480 || h === 1440 ? `${h}p` : `${w} \u00d7 ${h}`);
</script>
<section aria-label="Picture">
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={["box", { wiping: wipe > 0 && live }]} bind:this={box} onpointerdown={(e) => { if (wipe && live) { drag = true; box!.setPointerCapture(e.pointerId); move(e); } }} onpointermove={(e) => drag && move(e)} onpointerup={() => (drag = false)} onlostpointercapture={() => (drag = false)}>
    <canvas bind:this={canvas} class={{ seen }} aria-label="Your camera through Hush"></canvas>
    {#if live && wipe}
      <span class="tag">Your camera</span><span class="tag right">Hush</span>
      <div class="cut" style="left:{wipe * 100}%" role="slider" tabindex="0" aria-label="Compare" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(wipe * 100)} onkeydown={(e) => { const d = { ArrowLeft: -0.02, ArrowRight: 0.02 }[e.key]; if (d) { e.preventDefault(); wipe = Math.min(0.99, Math.max(0.01, wipe + d)); } }}><i><Icon name="arrows-left-right" size={18} /></i></div>
    {/if}
    {#if !live || !seen}
      <div class="state" role={s.error ? 'alert' : 'status'}>
        {#if s.covered}<Icon name="video-camera-slash" size={36} /><h2>Your camera is covered</h2><p>The real camera is switched off. Other apps see a dark card.</p><button class="btn" type="button" onclick={() => hush.act('cover')}>Uncover</button>
        {:else if s.phase === 'testing'}<h2>Trying every setting your camera has</h2><p>{s.progress ? `${s.progress[0] + 1} of ${s.progress[1]}` : ''}</p><progress max={s.progress?.[1] ?? 1} value={s.progress?.[0] ?? 0}></progress><button class="btn" type="button" onclick={() => invoke('camera_test', { on: false })}>Stop</button>
        {:else if s.phase === 'missing'}<Icon name="webcam" size={36} /><h2>{s.error}</h2><p>It shows up here as soon as you plug it in.</p>
        {:else if s.phase === 'failed'}<h2>The camera is not working</h2><p>{s.error}</p>{#if blocked}<button class="btn" type="button" onclick={() => invoke('open_windows', { page: 'camera' })}>Open Windows settings</button>{/if}
        {:else}<h2>Starting your camera</h2>{/if}
      </div>
    {/if}
  </div>
  <div class="bar">
    <Select label="Camera" value={c.camera} options={cams} change={(v) => hush.setCamera({ camera: v })}>{#snippet icon()}<Icon name="webcam" size={18} />{/snippet}</Select>
    <button class={['btn', { lit: wipe }]} type="button" aria-pressed={wipe > 0} disabled={!live} onclick={() => (wipe = wipe ? 0 : 0.5)}><Icon name="arrows-left-right" size={18} />Compare</button>
    <button class={['btn icon', { lit: hush.look.mirror }]} type="button" title="Mirror the picture" aria-label="Mirror the picture" aria-pressed={hush.look.mirror as boolean} onclick={() => { hush.remember(true); hush.look.mirror = !hush.look.mirror; hush.apply(); }}><Icon name="flip-horizontal" size={18} /></button>
    <button class={['btn', { covered: s.covered }]} type="button" aria-pressed={s.covered} onclick={() => hush.act('cover')}><Icon name={s.covered ? 'video-camera-slash' : 'video-camera'} size={18} />{s.covered ? 'Covered' : 'Cover'}</button>
    {#if live && s.mode}<p>{size(s.mode.w, s.mode.h)} at {Math.round(s.fps)} fps, {Math.round(s.delay)} ms delay</p>{/if}
  </div>
  {#each c.tools.filter((t) => t.sees || t.draws) as t (t.name)}<p class="tool"><Icon name="plug" size={18} />{doing(t)}</p>{/each}
  {#if s.warning}<p class="warn" role="alert">{s.warning}</p>{/if}
</section>
<style>
  section { padding: 12px 20px 12px; }
  .box { position: relative; aspect-ratio: 16 / 9; max-height: 56vh; margin: 0 auto; border-radius: 10px; background: var(--well); overflow: hidden; touch-action: none; } .wiping { cursor: ew-resize; }
  canvas { display: block; width: 100%; height: 100%; object-fit: cover; visibility: hidden; } .seen { visibility: visible; }
  .state { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 8px; padding: 24px; background: var(--well); color: var(--soft); text-align: center; } .state h2 { max-width: 22em; color: var(--ink); } .state p { max-width: 48ch; text-wrap: pretty; } .state .btn { margin-top: 8px; }
  progress { appearance: none; width: 260px; height: 4px; border: 0; } progress::-webkit-progress-bar { border-radius: 2px; background: var(--track); } progress::-webkit-progress-value { border-radius: 2px; background: var(--voice); transition: width 200ms; }
  .cut { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: #fff; outline-offset: 4px; } .cut i { position: absolute; top: 50%; left: -16px; display: grid; place-items: center; width: 34px; height: 34px; margin-top: -17px; border-radius: 17px; background: #fff; color: #15201c; }
  .tag { position: absolute; bottom: 10px; left: 10px; padding: 3px 8px; border-radius: 6px; background: rgb(10 16 14 / 0.72); color: #fff; font-size: 13px; font-weight: 600; } .right { left: auto; right: 10px; }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; } .bar > :global(.select) { flex: 1 1 170px; max-width: 250px; } .bar > :global(.select select) { width: 100%; } .bar p { margin-left: auto; color: var(--soft); }
  .lit { border-color: var(--voice); color: var(--voice); } .covered, .covered:hover:not(:disabled) { border-color: var(--bad); background: var(--bad-soft); color: var(--bad); }   .tool { display: flex; align-items: center; gap: 8px; margin-top: 10px; color: var(--soft); overflow-wrap: anywhere; } .warn { margin-top: 10px; color: var(--bad); }
</style>
