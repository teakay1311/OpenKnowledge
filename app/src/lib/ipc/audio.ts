import { settingsStore } from '../stores/settings.svelte';

export type SoundCue = 'complete' | 'correct' | 'wrong' | 'game' | 'flip' | 'task' | 'sample';

/** Spec F §4 priority: complete > correct/wrong > game > flip > task */
const CUE_PRIORITY: Record<SoundCue, number> = {
  complete: 50,
  correct: 40,
  wrong: 40,
  game: 30,
  flip: 20,
  task: 10,
  sample: 60,
};

let audioCtx: AudioContext | null = null;
let lastPlayedAt = 0;
let lastPriority = 0;

export function shouldPlayCue(
  cue: SoundCue,
  values: Record<string, unknown>,
  nowMs: number,
  lastMs: number,
  lastPrio: number,
): boolean {
  if (cue !== 'sample') {
    if (!values['audio.enabled']) return false;
    const key = `audio.events.${cue}`;
    if (key in values && !values[key]) return false;
  }
  const volume = Number(values['audio.volume'] ?? 40);
  if (volume <= 0) return false;
  const prio = CUE_PRIORITY[cue];
  // Within 120ms debounce window, suppress lower-priority cues (Spec F §4)
  if (nowMs - lastMs < 120 && prio < lastPrio) {
    return false;
  }
  return true;
}

function getContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const Ctor =
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  try {
    if (!audioCtx || audioCtx.state === 'closed') {
      audioCtx = new Ctor();
    }
    return audioCtx;
  } catch {
    audioCtx = null;
    return null;
  }
}

function scheduleNotes(ctx: AudioContext, notes: Array<{ freq: number; delay: number; dur: number }>, gainScalar: number): void {
  try {
    const base = ctx.currentTime;
    for (const n of notes) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(n.freq, base + n.delay);
      gain.gain.setValueAtTime(0.0001, base + n.delay);
      gain.gain.exponentialRampToValueAtTime(Math.max(0.001, gainScalar * 0.14), base + n.delay + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, base + n.delay + n.dur);
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.onended = () => {
        try {
          osc.disconnect();
          gain.disconnect();
        } catch {
          // ignore disconnect cleanup errors
        }
      };
      osc.start(base + n.delay);
      osc.stop(base + n.delay + n.dur + 0.02);
    }
  } catch {
    // WebAudio hardware/context errors must never break UI callers (M-29)
  }
}

function playNotes(notes: Array<{ freq: number; delay: number; dur: number }>, gainScalar: number): void {
  const ctx = getContext();
  if (!ctx) return;
  if (ctx.state === 'suspended') {
    const requestedAt = Date.now();
    void ctx
      .resume()
      .then(() => {
        // Only play if resume succeeded promptly so stale background sounds never burst on a later click (M-29)
        if (ctx.state === 'running' && Date.now() - requestedAt < 500) {
          scheduleNotes(ctx, notes, gainScalar);
        }
      })
      .catch(() => {});
    return;
  }
  scheduleNotes(ctx, notes, gainScalar);
}

export function playSoundCue(cue: SoundCue): boolean {
  const now = Date.now();
  const vals = settingsStore.values as unknown as Record<string, unknown>;
  if (!shouldPlayCue(cue, vals, now, lastPlayedAt, lastPriority)) {
    return false;
  }
  const vol = Math.min(100, Math.max(0, Number(vals['audio.volume'] ?? 40))) / 100;
  lastPlayedAt = now;
  lastPriority = CUE_PRIORITY[cue];

  switch (cue) {
    case 'complete':
      playNotes(
        [
          { freq: 523.25, delay: 0, dur: 0.14 },
          { freq: 659.25, delay: 0.1, dur: 0.14 },
          { freq: 783.99, delay: 0.2, dur: 0.24 },
        ],
        vol,
      );
      break;
    case 'correct':
    case 'sample':
      playNotes(
        [
          { freq: 587.33, delay: 0, dur: 0.11 },
          { freq: 783.99, delay: 0.08, dur: 0.16 },
        ],
        vol,
      );
      break;
    case 'wrong':
      playNotes(
        [
          { freq: 311.13, delay: 0, dur: 0.12 },
          { freq: 261.63, delay: 0.09, dur: 0.18 },
        ],
        vol,
      );
      break;
    case 'game':
      playNotes([{ freq: 698.46, delay: 0, dur: 0.1 }], vol);
      break;
    case 'flip':
      playNotes([{ freq: 440, delay: 0, dur: 0.06 }], vol * 0.7);
      break;
    case 'task':
      playNotes(
        [
          { freq: 493.88, delay: 0, dur: 0.1 },
          { freq: 659.25, delay: 0.09, dur: 0.16 },
        ],
        vol,
      );
      break;
  }
  return true;
}
