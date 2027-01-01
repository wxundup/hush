export type Sound = Record<string, any> & { strength: number };
export type Devices = { input: string; output: string; monitor: string; reference: string; channel: 'mix' | 'left' | 'right'; rawMode: boolean; inputGain: number; monitorGain: number; buffer: number };
export type Prefs = { theme: 'system' | 'dark' | 'light'; color: string; closeToTray: boolean; startHidden: boolean; preset: string; trayHint: boolean; welcomed: boolean; muteKey: string; toggleKey: string; voiceKey: string; recordKey: string; replayKey: string; stopKey: string; coverKey: string; lookKey: string; blurKey: string; talk: 'open' | 'talk' | 'mute'; talkKey: string; talkRelease: number; cues: boolean; remind: boolean; hearSounds: boolean; soundVolume: number; updates: boolean; tools: boolean };
export type Clip = { id: string; name: string; file: string; gain: number; key: string; ready: boolean };
export type DeviceInfo = { id: string; name: string; maker: string; kind: 'real' | 'virtual' | 'hush'; default: boolean };
export type Status = { running: boolean; input: string; inputName: string; output: string; outputName: string; micName: string; error: string | null; notice: string | null };
export type Driver = 'missing' | 'installing' | 'restart' | 'ready' | 'attached';
export type Live = { status: Status; devices: { inputs: DeviceInfo[]; outputs: DeviceInfo[] }; sound: Sound; on: boolean; mute: boolean; driver: Driver; driverError: string | null; sounds: Clip[]; deck: 'noApp' | 'ready' | 'connected' };
export type Preset = { id: string; name: string; about: string; sound: Sound; mine: boolean };
export type Boot = { live: Live; chosen: Devices; prefs: Prefs; presets: Preset[]; defaults: Sound; autostart: boolean; version: string; files: FileInfo[]; update: Update; camera: { view: Cam; look: Sound; preset: string; defaults: Sound; looks: (Omit<Preset, 'sound'> & { look: Sound })[] } }
/** `version` and `notes` belong to the newer Hush. */
export type Update = { state: '' | 'checking' | 'current' | 'found' | 'loading' | 'installing'; version: string; notes: string; progress: number; error: string | null };
export type FileInfo = { id: string; name: string; seconds: number; state: 'loading' | 'cleaning' | 'done' | 'failed'; progress: number; error: string | null; report: Report | null; sound: Sound; tunes: number };
export type Readings = Record<string, number> & { curve: number[]; before: number[]; after: number[]; loading: boolean; problem: string | null };
export type Frame = { steps: [number, number, number][]; read: Readings; load: number; gaps: number; latencyMs: number; listen: 'off' | 'live' | 'take'; original: boolean; takeLen: number; takePos: number; recording: boolean; usbAttached: boolean; usbStreaming: boolean; silent: boolean; playing: [string, number][]; file: number | null; held: boolean; mutedTalk: boolean; files: { id: string; on: boolean; at: number; original: boolean; read: Readings | null } };
export type Note = { id: string; level: 0 | 1 | 2; text: string };
export type Report = { noiseDb: number; voiceDb: number; snr: number; hum: number; clipped: number; decay: number; topHz: number; notes: Note[] };
export type Check = { phase: 'idle' } | { phase: 'quiet'; progress: number } | { phase: 'talk'; progress: number; heard: boolean } | { phase: 'working' } | { phase: 'done'; report: Report; sound: Sound } | { phase: 'failed'; why: string };
export type Mode = { kind: 'mjpg' | 'nv12' | 'yuy2' | 'i420'; w: number; h: number; fps: number };
export type Reading = { noise: number; gain: number; warmth: number; person: boolean; still: boolean; bright: number };
export type Dial = { id: string; min: number; max: number; step: number; def: number; value: number; auto: boolean; canAuto: boolean; canManual: boolean };
export type Rig = { mode: Mode | null; priority: 'picture' | 'speed'; fullSpeed: boolean; soft: boolean; mains: number | null; dials: Record<string, { value: number; auto: boolean }>; trials: { mode: Mode; fps: number; slow: number | null; error: string | null }[] };
export type Known = { name: string; sensor: string | null; megapixels: number | null; aperture: number | null; fov: number | null; focus: string | null; best: [number, number, number] | null; fastest: [number, number, number] | null; usb: string | null; note: string | null };
export type Sheet = { maker: string | null; product: string | null; serial: boolean; firmware: string; usb: string; faster: boolean; milliamps: number; uvc: string; lane: number | null; sizes: { kind: string; w: number; h: number; fps: number[] }[]; controls: string[]; extras: number };
export type Tool = { name: string; sees: boolean; changes: boolean; draws: boolean };
export type Cam = {
  tools: Tool[];
  status: { phase: 'idle' | 'starting' | 'live' | 'testing' | 'missing' | 'failed'; error: string | null; warning: string | null; covered: boolean; used: boolean; asked: [number, number, number] | null; face: 'off' | 'loading' | 'on' | 'nobody' | 'busy' | 'failed'; attached: boolean; mode: Mode | null; fps: number; sent: number; delay: number; work: number; graphics: string; reading: Reading; dials: Dial[]; maySlow: boolean | null; mains: number | null; modes: Mode[]; progress: [number, number] | null };
  cameras: { list: { id: string; name: string }[]; chosen: { id: string; name: string } | null; sheet: Sheet | null; known: Known | null; looked: boolean };
  on: boolean; improve: boolean; camera: string; key: string; rig: Rig; portError: string | null;
};
