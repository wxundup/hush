<script lang="ts">
  import { invoke } from '@tauri-apps/api/core'; import { hush } from './state.svelte';
  let { always = false, camera = false }: { always?: boolean; camera?: boolean } = $props();
  const d = $derived(hush.live.driver), err = $derived(hush.live.driverError);
  const wants = $derived(hush.chosen.output === 'hush' || hush.chosen.output === '' || hush.setup || always);
</script>
{#if d === 'missing' && wants}
  <div class={['strip', { always }]}><div><h3>{camera ? 'Give your better picture its own camera' : 'Give your clean voice its own microphone'}</h3><p>{err ?? `Adds ${camera ? '“Hush Camera” to Windows, for OBS, Discord and calls' : '“Microphone (Hush)” to Windows, for Discord, games and OBS'}. The driver is signed by Microsoft. USB devices drop out for a moment while it installs, and Windows may ask for a restart.`}</p></div>
    <button class="btn main" type="button" onclick={() => invoke('install_driver', { camera }).catch((e) => hush.say(String(e)))}>{err ? 'Try again' : 'Set up'}</button></div>
{:else if d === 'installing'}
  <div class={['strip', { always }]} role="status"><div><h3>Setting up the Hush {camera ? 'camera' : 'microphone'}</h3><p>Say yes when Windows asks. This takes under a minute.</p></div></div>
{:else if d === 'restart'}
  <div class={['strip', { always }]} role="status"><div><h3>Restart your PC to finish</h3><p>Windows loads the new driver on the next start. Then “{camera ? 'Hush Camera' : 'Microphone (Hush)'}” shows up by itself.</p></div></div>
{:else if d === 'ready' && err && wants}
  <div class={['strip', { always }]} role="alert"><div><h3>The Hush microphone did not connect</h3><p>{err}</p></div><button class="btn" type="button" onclick={() => invoke('reconnect')}>Try again</button></div>
{:else if always}
  <p class="soft">{d === 'attached' ? 'Connected. Pick “Microphone (Hush)” in any app.' : 'Installed. It connects when you send your voice to the Hush microphone.'}</p>
{/if}
<style>
  .strip { display: flex; align-items: center; justify-content: space-between; gap: 20px; flex: none; margin: 12px 20px 0; padding: 12px 14px 12px 16px; border-radius: 8px; background: var(--raised); } .strip .btn:not(.main) { background: var(--hover); } .strip .btn { flex: none; }
  .always { margin: 0; } p { color: var(--soft); font-size: 13.5px; text-wrap: pretty; } .strip p { margin-top: 2px; }
</style>
