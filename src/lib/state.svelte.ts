import { Channel, invoke } from '@tauri-apps/api/core';
import { listen as on } from '@tauri-apps/api/event';
import type { Boot, Cam, Check, Clip, Devices, FileInfo, Frame, Live, Prefs, Preset, Rig, Sound, Update } from './types';

import { tick } from 'svelte';
import { repaint } from './draw';
import { byId, features, groups } from './schema'; import { lookById, lookFeatures, lookGroups } from './look';

export const TRACE = 240;
/** Things that only make sense for a live mic, left out for files. */
export const MIC_ONLY = ['echo', 'hardware'];
const QUIET = { noise: 0, room: 0, echo: 0, hum: 0, pops: 0, clip: 0, focus: 0, autoGain: 0, shout: 0, loudness: 0, compressor: 0, limiter: 0, deEss: 0, lufs: -70, speechLevel: -60, pitchIn: 0, pitchOut: 0, vad: 0, delayMs: 0, loading: false, problem: null, curve: Array(11).fill(0), before: Array(72).fill(-100), after: Array(72).fill(-100) } as unknown as Frame['read'];
class Hush {
  ready = $state(false); failed = $state('');
  /** The live mic's settings, and each file's own. Every control works on `sound`, which is whichever you are looking at. */
  mic = $state<Sound>({ strength: 1 }); files = $state<FileInfo[]>([]); file = $state(''); private takes = $state<Record<string, { sound: Sound; preset: string; tunes: number }>>({}); defaults: Sound = { strength: 1 };
  chosen = $state<Devices>({} as Devices); prefs = $state<Prefs>({} as Prefs); presets = $state<Preset[]>([]);
  live = $state<Live>({} as Live); autostart = $state(false); version = ''; update = $state<Update>({ state: '', version: '', notes: '', progress: 0, error: null });
  frame = $state.raw<Frame | null>(null);
  check = $state<Check>({ phase: 'idle' });
  /** The camera: what it is doing, its look, and the presets for that look. */
  cam = $state<Cam>({} as Cam); look = $state<Sound>({ strength: 1 }); looks = $state<Preset[]>([]); lookPreset = $state(''); lookDefaults: Sound = { strength: 1 };
  page = $state<'live' | 'sound' | 'camera' | 'files' | 'board' | 'settings'>('live'); tab = $state<'devices' | 'keys' | 'app'>('devices');
  /** Shows the webcam on the Live page although no app is using it. */
  peek = $state(false);
  /** The setting whose details are on screen. */
  private picked = $state({ sound: 'noise', camera: 'hardware', files: '' }); private get list() { return this.page === 'camera' || this.page === 'files' ? this.page : 'sound'; } get selected() { return this.picked[this.list]; } set selected(v: string) {
    this.picked[this.list] = v; if (this.list !== 'sound') return;
    // Its place is taken by a finished mic check, or by the offer to run one.
    if (this.check.phase === 'done' || this.check.phase === 'failed') this.cancelCheck(); else if (this.check.phase === 'idle' && !this.prefs.welcomed) this.setPrefs({ welcomed: true });
  }
  setup = $state(false); spot = $state('');
  toast = $state<{ text: string; undo?: boolean } | null>(null);
  private undos = $state<Record<string, number>>({}); adding = $state(false);
  steps: [number, number, number][] = []; total = 0; traces: Record<string, number[]> = {};
  private past: Record<string, { sound: Sound; preset: string }[]> = {}; private changed_ = new Set<string>(); private lastEdit: Record<string, number> = {}; private sending = false; private toastTimer = 0; private polling = 0;

  private get take() { return this.page === 'files' ? this.takes[this.file] : undefined; }
  private get key() { return this.page === 'camera' ? 'camera' : this.take ? this.file : ''; }
  get sound() { return this.page === 'camera' ? this.look : (this.take?.sound ?? this.mic); } set sound(v: Sound) { if (this.page === 'camera') this.look = v; else if (this.take) this.take.sound = v; else this.mic = v; }
  /** Factory values, features and presets of whatever this page is about. */
  get base() { return this.page === 'camera' ? this.lookDefaults : this.defaults; }
  get catalog() { return this.page === 'camera' ? { features: lookFeatures, groups: lookGroups, byId: lookById } : { features, groups, byId }; }
  get presetList() { return this.page === 'camera' ? this.looks : this.presets; }
  get presetId() { return this.page === 'camera' ? this.lookPreset : this.take ? this.take.preset : this.prefs.preset; }
  private at(key: string) { return key === 'camera' ? { sound: this.look, preset: this.lookPreset } : key ? this.takes[key] : { sound: this.mic, preset: this.prefs.preset }; }
  private setPreset(id: string) { if (this.page === 'camera') { this.lookPreset = id; this.apply(); } else if (this.take) this.take.preset = id; else if (id !== this.prefs.preset) this.setPrefs({ preset: id }); }
  /** A file that is still loading has no settings yet, and the mic's must not stand in for them. */
  private get blank() { return this.page === 'files' && !this.take; }
  get canUndo() { return !this.blank && (this.undos[this.key] ?? 0) > 0; }
  get item() { return this.files.find((f) => f.id === this.file); }
  /** Whether sound is passing through the settings on screen right now. */
  get flowing() { return this.page === 'camera' ? this.cam.improve && this.cam.status.phase === 'live' : this.page === 'files' ? !!this.frame?.files.on : this.live.on; }
  get readings() { return (this.page === 'camera' ? this.cam.status.reading : this.frame?.read) as Frame['read'] | undefined; }

  async start() {
    const pipe = new Channel<Frame>();
    pipe.onmessage = (f) => this.receive(f);
    try {
      const b = await invoke<Boot>('boot', { frames: pipe });
      this.live = b.live; this.mic = b.live.sound; this.gotFiles(b.files); this.chosen = b.chosen; this.prefs = b.prefs; this.presets = b.presets; this.defaults = b.defaults; this.autostart = b.autostart; this.version = b.version; this.update = b.update;
      const c = b.camera; this.cam = c.view; this.look = c.look; this.lookPreset = c.preset; this.lookDefaults = c.defaults; this.gotLooks(c.looks);
      if (!b.prefs.welcomed) this.page = 'sound';
      this.theme(); this.ready = true;
    } catch (e) { this.failed = String(e); }
    on<Live>('live', (e) => {
      this.live = e.payload;
      // The engine may step down to a lighter model by itself; show that.
      if (Date.now() - (this.lastEdit[''] ?? 0) > 1000 && this.mic.noise && e.payload.sound.noise.engine !== this.mic.noise.engine) this.mic.noise.engine = e.payload.sound.noise.engine;
    });
    on<Devices>('devices', (e) => (this.chosen = e.payload));
    on<string>('say', (e) => this.say(e.payload));
    // A shortcut or Stream Deck button changed the sound.
    on<[Sound, Prefs]>('changed', (e) => { this.remember(true, ''); [this.mic, this.prefs] = e.payload; });
    on<Cam>('camera', (e) => { if (Date.now() - this.camEdit > 400) this.cam = e.payload; else this.cam.status = e.payload.status; });
    on<[Sound, string]>('look', (e) => { this.remember(true, 'camera'); [this.look, this.lookPreset] = e.payload; });
    on<Update>('update', (e) => (this.update = e.payload));
    matchMedia('(prefers-color-scheme: light)').addEventListener('change', () => this.theme());
    on('updates', () => this.showUpdates());
    on<FileInfo[]>('files', (e) => this.gotFiles(e.payload));
  }
  private receive(f: Frame) {
    if (this.page === 'files') f.read = f.files.read ?? QUIET;
    this.steps.push(...f.steps); this.total += f.steps.length; if (this.steps.length > 3000) this.steps.splice(0, this.steps.length - 2600);
    for (const k of ['noise', 'room', 'echo', 'focus', 'pops', 'clip', 'loudness', 'compressor', 'limiter', 'deEss']) this.push(k, f.read[k]);
    for (const k of ['pitchIn', 'pitchOut']) this.push(k, f.read[k]);
    this.push('autoGain', f.read.autoGain + f.read.shout);
    this.frame = f;
  }
  private push(k: string, v: number) { const t = (this.traces[k] ??= Array(TRACE).fill(0)); t.push(v); t.shift(); }
  theme() { const t = this.prefs.theme; document.documentElement.dataset.color = this.prefs.color; document.documentElement.toggleAttribute('data-light', t === 'light' || (t === 'system' && matchMedia('(prefers-color-scheme: light)').matches)); repaint(); }

  /** Call before changing the sound. Edits close together count as one step for undo. */
  remember(force = false, key = this.key) {
    const now = Date.now();
    if (force || now - (this.lastEdit[key] ?? 0) > 700) { const p = (this.past[key] ??= []); const { sound, preset } = this.at(key); p.push({ sound: $state.snapshot(sound) as Sound, preset }); if (p.length > 100) p.shift(); this.undos[key] = p.length; }
    this.lastEdit[key] = now;
  }
  /** Sends the newest state, at most one message in flight, so dragging a slider never queues up. */
  async apply(key = this.key) {
    this.changed_.add(key); if (this.sending) return;
    this.sending = true;
    for (const id of this.changed_) { this.changed_.delete(id); if (id && id !== 'camera' && !this.takes[id]) continue; await (id === 'camera' ? invoke('set_look', { look: $state.snapshot(this.look), preset: this.lookPreset }) : id ? invoke('file_sound', { id, sound: $state.snapshot(this.takes[id].sound) }) : invoke('set_sound', { sound: $state.snapshot(this.mic) })); }
    this.sending = false;
  }
  edit(feature: string, key: string, value: unknown) {
    this.remember(); this.sound[feature][key] = value;
    // Moving a slider of something that is off means you want to hear it.
    if (key !== 'on' && this.sound[feature].on === false) this.sound[feature].on = true;
    this.apply();
  }
  /** Changes the live mic from a page that shows something else. */
  changeMic(f: (m: Sound) => void) { this.remember(true, ''); f(this.mic); this.apply(''); }
  setStrength(v: number) { this.remember(); this.sound.strength = v; this.apply(); }
  replace(s: Sound) { this.remember(true); this.sound = structuredClone($state.snapshot(s) as Sound); this.apply(); }
  undo() { if (this.blank) return; const p = this.past[this.key]?.pop(); if (!p) return; this.undos[this.key]--; this.sound = p.sound; this.setPreset(p.preset); this.lastEdit[this.key] = 0; this.apply(); this.toast = null; }
  resetFeature(id: string) { this.remember(true); this.sound[id] = structuredClone(this.base[id]); this.apply(); }

  setDevices(d: Partial<Devices>) { Object.assign(this.chosen, d); invoke('set_devices', { devices: $state.snapshot(this.chosen) }); }
  async setPrefs(p: Partial<Prefs>) {
    const old = $state.snapshot(this.prefs); Object.assign(this.prefs, p); this.theme();
    try { await invoke('set_prefs', { prefs: $state.snapshot(this.prefs) }); } catch (e) { this.prefs = old; this.theme(); this.say(String(e)); }
  }
  async setAutostart(v: boolean) { try { await invoke('set_autostart', { on: v }); this.autostart = v; } catch (e) { this.say(String(e)); } }
  /** The built-in presets are about cleaning, so they leave your changed voice alone. */
  usePreset(p: Preset) { this.replace(p.mine || this.page === 'camera' ? p.sound : { ...p.sound, voice: this.sound.voice, inTune: this.sound.inTune, effect: this.sound.effect }); this.setPreset(p.id); }
  useLook(p: Preset) { this.remember(true, 'camera'); this.look = structuredClone($state.snapshot(p.sound) as Sound); this.lookPreset = p.id; this.apply('camera'); }
  private gotLooks(l: Boot['camera']['looks']) { this.looks = l.map(({ look, ...p }) => ({ ...p, sound: look })); }
  async savePreset(name: string) {
    if (this.page === 'camera') try { this.gotLooks(await invoke('save_look', { name, look: $state.snapshot(this.look) })); this.lookPreset = this.looks.find((p) => p.mine && p.name.toLowerCase() === name.trim().toLowerCase())?.id ?? this.lookPreset; return true; } catch (e) { this.say(String(e)); return false; }
    try { this.presets = await invoke<Preset[]>('save_preset', { name, sound: $state.snapshot(this.sound) }); const p = this.presets.find((p) => p.mine && p.name.toLowerCase() === name.trim().toLowerCase()); if (p) { if (this.take) this.take.preset = p.id; else this.prefs.preset = p.id; } return true; } catch (e) { this.say(String(e)); return false; }
  }
  async deletePreset(id: string) { if (this.page === 'camera') this.gotLooks(await invoke('delete_look', { id })); else this.presets = await invoke<Preset[]>('delete_preset', { id }); this.setPreset(''); }
  get preset() { return this.presetList.find((p) => p.id === this.presetId); }
  get changed() { const p = this.preset; if (!p) return false; const { voice, inTune, effect, ...rest } = p.sound; return !same(p.mine || this.page === 'camera' ? p.sound : rest, this.sound); }
  pick(id: string, set: Record<string, number>) { this.remember(true); Object.assign(this.sound[id], set, { on: true }); this.apply(); }

  say(text: string, undo = false) { this.toast = { text, undo }; clearTimeout(this.toastTimer); this.toastTimer = window.setTimeout(() => (this.toast = null), 6000); }
  setOn(v: boolean) { this.live.on = v; invoke('set_on', { on: v }); }
  setMute(v: boolean) { this.live.mute = v; invoke('set_mute', { mute: v }); }
  async act(name: string, id = '') { try { await invoke('act', { name, id }); } catch (e) { this.say(String(e)); } }
  async addSounds(paths: string[]) { if (!paths.length) return; this.adding = true; const wrong = await invoke<string[]>('add_sounds', { paths }); this.adding = false; if (wrong.length) this.say(wrong.length > 1 ? `${wrong[0]} ${wrong.length - 1} more could not be added.` : wrong[0]); }
  async setClip(c: Clip) { try { await invoke('set_sound_clip', { id: c.id, name: c.name, gain: c.gain, key: c.key }); } catch (e) { this.say(String(e)); } }
  listen(mode: 'off' | 'live' | 'take') { invoke('listen', { mode }); }
  original(v: boolean) { invoke('set_original', { original: v }); }

  private gotFiles(list: FileInfo[]) {
    this.files = list;
    for (const f of list) if (f.report && this.takes[f.id]?.tunes !== f.tunes) this.takes[f.id] = { sound: f.sound, preset: '', tunes: f.tunes };
    if (list.length ? !this.item : this.file) this.choose(list[0]?.id ?? '');
  }
  async addFiles(paths: string[]) { if (!paths.length) return; const id = await invoke<string | null>('files_add', { paths }); if (id) this.choose(id); }
  choose(id: string) { this.file = id; this.traces = {}; invoke('file_choose', { id }); }
  removeFile(id: string) { const i = this.files.findIndex((f) => f.id === id); const next = this.files[i + 1] ?? this.files[i - 1]; this.files = this.files.filter((f) => f.id !== id); if (id === this.file) this.choose(next?.id ?? ''); invoke('file_remove', { id }); delete this.takes[id]; delete this.past[id]; }
  async tuneFile() { this.remember(true); try { await invoke('file_tune', { id: this.file }); } catch (e) { this.say(String(e)); } }
  async playFile(on: boolean) { try { await invoke('file_play', { on }); } catch (e) { this.say(String(e)); } }

  private camEdit = 0;
  /** Changes what the camera page controls besides the look. The window shows it at once. */
  async setCamera(c: { on?: boolean; improve?: boolean; camera?: string; rig?: Partial<Rig> }) {
    this.camEdit = Date.now(); const { rig, ...rest } = c; Object.assign(this.cam, rest); if (rig) Object.assign(this.cam.rig, rig);
    this.cam = await invoke<Cam>('set_camera', { change: { ...rest, ...(rig && { rig: [this.cam.key, $state.snapshot(this.cam.rig)] }) } });
  }
  setDial(id: string, value: number, auto: boolean) { const d = this.cam.status.dials.find((d) => d.id === id); if (d) { d.value = value; d.auto = auto; } this.setCamera({ rig: { dials: { ...this.cam.rig.dials, [id]: { value, auto } } } }); }

  open(id: string, spot = '') { if (this.page !== 'files' && this.page !== 'camera') this.page = 'sound'; this.selected = id; this.spot = spot; }

  async showUpdates() { this.page = 'settings'; this.tab = 'app'; await tick(); document.getElementById('updates')?.scrollIntoView({ block: 'start' }); }

  startCheck() {
    this.page = 'sound'; invoke('start_check'); this.check = { phase: 'quiet', progress: 0 };
    clearInterval(this.polling);
    this.polling = window.setInterval(async () => {
      const c = await invoke<Check>('check'); if (this.check.phase === 'idle') return;
      this.check = c;
      if (c.phase === 'done' || c.phase === 'failed') clearInterval(this.polling);
      // You may have gone to the Files page meanwhile, and this is about the mic.
      if (c.phase === 'done') { this.remember(true, ''); this.mic = structuredClone(c.sound); this.apply(''); this.setPrefs({ preset: '', welcomed: true }); }
    }, 90);
  }
  cancelCheck() { clearInterval(this.polling); this.check = { phase: 'idle' }; invoke('cancel_check'); }
}
/** Numbers cross to the engine as 32-bit, so 0.92 comes back as 0.9200000166. */
function same(a: any, b: any): boolean {
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) < 1e-3 * Math.max(1, Math.abs(a));
  if (a && typeof a === 'object') return Object.keys(a).every((k) => same(a[k], b?.[k]));
  return a === b;
}
export const hush = new Hush();
