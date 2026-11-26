/// <reference types="vite/client" />
import orderFilled from '../sounds/order-filled.mp3?url';
import levelUp from '../sounds/level-up.mp3?url';
import orb from '../sounds/orb.mp3?url';
import aura from '../sounds/aura.mp3?url';
import punch from '../sounds/punch.mp3?url';
import charm from '../sounds/charm.mp3?url';
import wobble from '../sounds/wobble.mp3?url';
import knockout from '../sounds/knockout.mp3?url';
import kaChing from '../sounds/ka-ching.mp3?url';

/** The sounds a fill can play: the id a setting saves, the name it shows, the file. */
export const SOUNDS = [
    { id: 'order-filled', name: 'Order Filled', url: orderFilled },
    { id: 'level-up', name: 'Level Up', url: levelUp },
    { id: 'orb', name: 'Orb', url: orb },
    { id: 'aura', name: 'Aura', url: aura },
    { id: 'punch', name: 'Punch', url: punch },
    { id: 'charm', name: 'Charm', url: charm },
    { id: 'wobble', name: 'Wobble', url: wobble },
    { id: 'knockout', name: 'Knockout', url: knockout },
    { id: 'ka-ching', name: 'Ka-ching', url: kaChing },
] as const;

export type SoundId = (typeof SOUNDS)[number]['id'];

export const isSoundId = (v: unknown): v is SoundId => SOUNDS.some((s) => s.id === v);

/** Below this a sample counts as silence. */
const SILENCE = 0.01;
/** The peak every sound is brought to, so one volume setting suits them all. */
const PEAK = 0.8;
/** Silence kept before the first audible sample, so a sound eases in instead of starting clipped. */
const LEAD_S = 0.08;

/**
 * Where a decoded sound becomes audible (a sample index) and its loudest sample. The files
 * start with up to most of a second of silence; skipping all but a short lead of it is what
 * makes a fill sound the moment it lands.
 */
export function audibleRange(channels: readonly Float32Array[]): { first: number; peak: number } {
    let first = Infinity;
    let peak = 0;
    for (const data of channels) {
        for (let i = 0; i < data.length; i++) {
            const v = Math.abs(data[i]!);
            if (v >= SILENCE && i < first) first = i;
            if (v > peak) peak = v;
        }
    }
    return { first: Number.isFinite(first) ? first : 0, peak };
}

interface Clip {
    buffer: AudioBuffer;
    /** Seconds of leading silence to skip. */
    start: number;
    gain: number;
}

let ctx: AudioContext | null = null;
const clips = new Map<SoundId, Promise<Clip | null>>();
let playing: AudioBufferSourceNode | null = null;
const GESTURES = ['pointerdown', 'keydown'] as const;

function context(): AudioContext | null {
    if (ctx) return ctx;
    if (typeof AudioContext === 'undefined') return null;
    const c = new AudioContext({ latencyHint: 'interactive' });
    ctx = c;
    // The webview keeps audio suspended until the user's first gesture; waking it then lets a later fill sound.
    const wake = (): void => {
        void c.resume().then(() => {
            for (const type of GESTURES) removeEventListener(type, wake, true);
        }, () => {});
    };
    for (const type of GESTURES) addEventListener(type, wake, true);
    return c;
}

/** Fetches and decodes a sound before it is first needed: a fill then plays it with no wait. */
export function preloadSound(id: SoundId): Promise<Clip | null> {
    let clip = clips.get(id);
    if (!clip) {
        const c = context();
        const url = SOUNDS.find((s) => s.id === id)?.url;
        clip = c && url
            ? fetch(url)
                .then((r) => r.arrayBuffer())
                .then((bytes) => c.decodeAudioData(bytes))
                .then((buffer) => {
                    const channels = Array.from({ length: buffer.numberOfChannels }, (_, i) => buffer.getChannelData(i));
                    const { first, peak } = audibleRange(channels);
                    const start = Math.max(0, first / buffer.sampleRate - LEAD_S);
                    return { buffer, start, gain: peak > 0 ? Math.min(PEAK / peak, 4) : 1 };
                })
                .catch(() => null)
            : Promise.resolve(null);
        clips.set(id, clip);
    }
    return clip;
}

/** Plays a sound at `volume` (0–100), cutting off the one still playing. */
export function playSound(id: SoundId, volume: number): void {
    const c = context();
    if (!c || !(volume > 0)) return;
    void preloadSound(id).then((clip) => {
        if (!clip) return;
        if (c.state !== 'running') void c.resume().catch(() => {});
        try {
            playing?.stop();
        } catch {
            // already ended
        }
        const source = c.createBufferSource();
        source.buffer = clip.buffer;
        const gain = c.createGain();
        gain.gain.value = clip.gain * Math.min(volume, 100) / 100;
        source.connect(gain).connect(c.destination);
        source.start(0, clip.start);
        playing = source;
    });
}
