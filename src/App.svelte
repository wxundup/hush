<script lang="ts">
  import Icon from './lib/Icon.svelte'; import Inspector from './lib/Inspector.svelte'; import CameraPage from './lib/CameraPage.svelte'; import Board from './lib/Board.svelte'; import FileReport from './lib/FileReport.svelte'; import FileStage from './lib/FileStage.svelte'; import MicCheck from './lib/MicCheck.svelte'; import Mixer from './lib/Mixer.svelte'; import Settings from './lib/Settings.svelte'; import Setup from './lib/Setup.svelte'; import Stage from './lib/Stage.svelte'; import Switch from './lib/Switch.svelte';
  import { hush } from './lib/state.svelte'; import { clock } from './lib/draw';
  hush.start();
  const pages = [['sound', 'Voice'], ['camera', 'Camera'], ['files', 'Files'], ['board', 'Soundboard'], ['devices', 'Devices'], ['settings', 'Settings']] as const;
  function key(e: KeyboardEvent) {
    const t = e.target as HTMLElement; const typing = t instanceof HTMLInputElement && t.type !== 'range';
    if (e.ctrlKey && e.key.toLowerCase() === 'z' && !typing) { e.preventDefault(); hush.undo(); }
  }
</script>
<svelte:window onkeydown={key} oncontextmenu={(e) => { if (!(e.target instanceof HTMLInputElement)) e.preventDefault(); }} />
{#if hush.failed}<main class="center"><h2>Hush could not start</h2><p class="soft">{hush.failed}</p></main>
{:else if hush.ready}
<main>
  <header>
    <h1>Hush</h1>
    <nav aria-label="Pages">{#each pages as [id, name] (id)}<button type="button" aria-current={hush.page === id ? 'page' : undefined} onclick={() => (hush.page = id)}>{name}</button>{/each}</nav>
    {#if hush.frame?.mutedTalk}<span class="live" role="status">You are muted</span>{:else if hush.frame?.file != null}<button class="btn rec" type="button" onclick={() => hush.act('record')}><Icon name="stop" size={18} />Recording {clock(hush.frame.file)}</button>{/if}
    {#if hush.update.version}<button class="btn" type="button" onclick={() => hush.showUpdates()}><Icon name="arrow-circle-up" size={18} />{hush.update.state === 'loading' ? `Updating ${Math.round(hush.update.progress * 100)}%` : 'Update'}</button>{/if}
    <button class={['btn mute', { muted: hush.live.mute }]} type="button" aria-pressed={hush.live.mute} onclick={() => hush.setMute(!hush.live.mute)}><Icon name={hush.live.mute ? 'microphone-slash' : 'microphone'} size={18} />{hush.live.mute ? 'Muted' : 'Mute'}</button>
    {#if hush.page === 'camera'}<span class="master"><span>{hush.cam.improve ? 'Look on' : 'Look off'}</span><Switch big on={hush.cam.improve} label="Improve my picture" change={(v) => hush.setCamera({ improve: v })} /></span>
    {:else if hush.page !== 'files'}<span class="master"><span>{hush.live.on ? 'Cleaning on' : 'Cleaning off'}</span><Switch big on={hush.live.on} label="Clean my mic" change={(v) => hush.setOn(v)} /></span>{/if}
  </header>
  {#if hush.page === 'files' && !hush.files.length}<div class="other"><FileStage /></div>
  {:else if hush.page === 'sound' || hush.page === 'files'}
    {#if hush.page === 'files'}<FileStage />{:else}<Setup /><Stage />{/if}
    <div class="body"><section class="mixer" aria-label="All settings" inert={hush.page === 'files' && !hush.item?.report}><Mixer /></section>
      <aside aria-label="Details">{#if hush.page === 'files' && (!hush.feature || !hush.item?.report)}<FileReport />{:else if hush.feature}<Inspector />{:else}<MicCheck />{/if}</aside></div>
  {:else if hush.page === 'camera'}<CameraPage />
  {:else if hush.page === 'board'}<div class="other"><Board /></div>
  {:else}<div class="other"><Settings page={hush.page} /></div>{/if}
</main>
{#if hush.toast}<div class="toast" role="status"><span>{hush.toast.text}</span><button class="btn plain icon" type="button" aria-label="Dismiss" onclick={() => (hush.toast = null)}><Icon name="x" size={16} /></button></div>{/if}
{/if}
<style>
  main { height: 100%; display: flex; flex-direction: column; } .center { align-items: center; justify-content: center; gap: 8px; }
  header { display: flex; align-items: center; gap: 12px; padding: 10px 20px 8px; } h1 { font-size: 22px; font-weight: 750; letter-spacing: -0.03em; line-height: 1; }
  nav { display: flex; gap: 2px; margin: 0 auto 0 16px; } nav button { height: 36px; padding: 0 12px; border: 0; border-radius: 8px; background: none; color: var(--soft); font: inherit; font-weight: 600; } nav button:hover { color: var(--ink); background: var(--panel); } nav [aria-current] { color: var(--ink); background: var(--raised); }
  .live { display: flex; align-items: center; gap: 8px; color: var(--bad); font-weight: 600; }
  .rec { border-color: var(--bad); color: var(--bad); }
  .muted, .muted:hover:not(:disabled) { border-color: var(--bad); background: var(--bad-soft); color: var(--bad); } .master { display: flex; align-items: center; gap: 10px; margin-left: 8px; font-weight: 600; } .master > span { min-width: 88px; text-align: right; }
  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) clamp(320px, 34%, 460px); border-top: 1px solid var(--line); }
  .mixer { display: flex; flex-direction: column; min-height: 0; padding: 12px 0 0 8px; container-type: inline-size; } aside { overflow-y: auto; padding: 12px 20px 32px; border-left: 1px solid var(--line); background: var(--panel); }
  .other { flex: 1; min-height: 0; border-top: 1px solid var(--line); }
  .toast { position: fixed; left: 50%; bottom: 20px; display: flex; align-items: center; gap: 8px; max-width: 560px; padding: 6px 6px 6px 16px; border-radius: 10px; background: var(--raised); box-shadow: 0 0 0 1px var(--line), 0 12px 32px -8px rgb(0 0 0 / 0.5); transform: translateX(-50%); }
</style>
