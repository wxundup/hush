<script lang="ts">
  import { Channel, invoke } from '@tauri-apps/api/core';
  import Badge from './Badge.svelte'; import Icon from './Icon.svelte'; import { hush } from './state.svelte';
  /** `wipe` above 0 shows the plain camera on the left of that line. */
  let { wipe = $bindable(0) }: { wipe?: number } = $props();
  let box = $state<HTMLElement>(), canvas = $state<HTMLCanvasElement>(), drag = $state(false), seen = $state(false), busy = false;
  const c = $derived(hush.cam), s = $derived(c.status), live = $derived(s.phase === 'live' && !s.covered), blocked = $derived(!!s.error?.includes('blocking'));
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
</script>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={["box", { wiping: wipe > 0 && live }]} bind:this={box} onpointerdown={(e) => { if (wipe && live) { drag = true; box!.setPointerCapture(e.pointerId); move(e); } }} onpointermove={(e) => drag && move(e)} onpointerup={() => (drag = false)} onlostpointercapture={() => (drag = false)}>
    <canvas bind:this={canvas} class={{ seen }} aria-label="Your camera through Hush"></canvas>
    {#if live && wipe}
      <span class="tag">Your camera</span><span class="tag right">Hush</span>
      <div class="cut" style="left:{wipe * 100}%" role="slider" tabindex="0" aria-label="Compare" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(wipe * 100)} onkeydown={(e) => { const d = { ArrowLeft: -0.02, ArrowRight: 0.02 }[e.key]; if (d) { e.preventDefault(); wipe = Math.min(0.99, Math.max(0.01, wipe + d)); } }}><i><Icon name="arrows-left-right" size={18} /></i></div>
    {/if}
    {#if !live || !seen}
      <div class="state deep" role={s.error ? 'alert' : 'status'}>
        {#if s.covered}<Badge mark={['circle', 'one']} icon="video-camera-slash" size={72} /><h2>Your camera is covered</h2><p>The real camera is switched off. Other apps see a dark card.</p><button class="btn" type="button" onclick={() => hush.act('cover')}>Uncover</button>
        {:else if s.phase === 'testing'}<h2>Trying every setting your camera has</h2><p>{s.progress ? `${s.progress[0] + 1} of ${s.progress[1]}` : ''}</p><progress max={s.progress?.[1] ?? 1} value={s.progress?.[0] ?? 0}></progress><button class="btn" type="button" onclick={() => invoke('camera_test', { on: false })}>Stop</button>
        {:else if s.phase === 'missing'}<Badge mark={['circle', 'one']} icon="webcam" size={72} /><h2>{s.error}</h2>
        {:else if s.phase === 'failed'}<h2>The camera is not working</h2><p>{s.error}</p>{#if blocked}<button class="btn" type="button" onclick={() => invoke('open_windows', { page: 'camera' })}>Open Windows settings</button>{/if}
        {:else}<h2>Starting your camera</h2>{/if}
      </div>
    {/if}
  </div>
<style>
  .box { position: relative; width: 100%; height: 100%; overflow: hidden; touch-action: none; } .box:has(.seen) { background: #000; } .wiping { cursor: ew-resize; }
  canvas { display: block; width: 100%; height: 100%; object-fit: contain; visibility: hidden; } .seen { visibility: visible; }
  .state { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 8px; padding: 24px; color: var(--soft); text-align: center; } .state h2 { max-width: 22em; color: var(--ink); } .state p { max-width: 48ch; text-wrap: pretty; } .state .btn { margin-top: 8px; }
  progress { appearance: none; width: 260px; height: 8px; border: 0; } progress::-webkit-progress-bar { border-radius: 4px; background: var(--track); } progress::-webkit-progress-value { border-radius: 4px; background: var(--fill); transition: width 200ms; }
  .cut { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: #fff; outline-offset: 4px; } .cut i { position: absolute; top: 50%; left: -16px; display: grid; place-items: center; width: 34px; height: 34px; margin-top: -17px; border-radius: 17px; background: #fff; color: #16181b; }
  .tag { position: absolute; bottom: 14px; left: 14px; padding: 3px 9px; border-radius: 8px; background: rgb(12 13 15 / 0.72); color: #fff; font-size: 13px; font-weight: 600; } .right { left: auto; right: 14px; }
</style>
