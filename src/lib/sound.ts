/** Short feedback sounds made in the browser (no audio files). Turned off with settings sound_off = '1'. */
let ctx: AudioContext | null = null
let muted = false

export const setSoundMuted = (m: boolean) => { muted = m }

function tone(freq: number, start: number, dur: number, gain = 0.18, type: OscillatorType = 'sine') {
  if (!ctx) return
  const o = ctx.createOscillator()
  const g = ctx.createGain()
  o.type = type
  o.frequency.value = freq
  g.gain.setValueAtTime(0.0001, ctx.currentTime + start)
  g.gain.exponentialRampToValueAtTime(gain, ctx.currentTime + start + 0.02)
  g.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + start + dur)
  o.connect(g).connect(ctx.destination)
  o.start(ctx.currentTime + start)
  o.stop(ctx.currentTime + start + dur + 0.05)
}

/** kind: new order / KOT (two-note chime), success (rising), error (low buzz), click (tick) */
export function play(kind: 'order' | 'kot' | 'success' | 'error' | 'click') {
  if (muted) return
  try {
    ctx ??= new AudioContext()
    if (ctx.state === 'suspended') ctx.resume().catch(() => {})
    if (kind === 'order') { tone(880, 0, 0.18); tone(1175, 0.16, 0.3); tone(880, 0.5, 0.18); tone(1175, 0.66, 0.35) }
    else if (kind === 'kot') { tone(660, 0, 0.15); tone(990, 0.13, 0.28) }
    else if (kind === 'success') { tone(523, 0, 0.12); tone(659, 0.1, 0.12); tone(784, 0.2, 0.25) }
    else if (kind === 'error') tone(196, 0, 0.35, 0.2, 'square')
    else tone(1400, 0, 0.05, 0.08)
  } catch {
    /* no audio device */
  }
}
