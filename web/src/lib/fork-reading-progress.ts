/**
 * Fork: how far a local model is in reading the chat, from the model
 * server's own progress lines ("reading the prompt: 213,351 of 303,067
 * tokens, 106 s so far"). Shown while the first answer of a long chat waits.
 */
export interface ReadingProgress {
  read: number
  total: number
  percent: number
  /** Seconds left at the speed so far, or null when it cannot be told yet. */
  secondsLeft: number | null
}

const LINE = /reading the prompt:\s*([\d,]+)\s+of\s+([\d,]+)\s+tokens(?:,\s*(\d+)\s*s so far)?/
/** Shorter reads end before a line about them would help. */
const MIN_TOTAL = 20_000

/** The progress the newest line reports, or null when the model is not reading a long prompt now. */
export function readingProgress(log: readonly string[]): ReadingProgress | null {
  const last = log[log.length - 1]
  if (!last) return null
  const m = LINE.exec(last)
  if (!m) return null
  const read = Number(m[1].replace(/,/g, ''))
  const total = Number(m[2].replace(/,/g, ''))
  if (!(total >= MIN_TOTAL) || read >= total - 8) return null
  const seconds = m[3] ? Number(m[3]) : 0
  const secondsLeft = seconds > 0 && read > 0 ? Math.round(((total - read) * seconds) / read) : null
  return { read, total, percent: Math.floor((read / total) * 100), secondsLeft }
}

function compact(n: number): string {
  return n >= 1000 ? `${Math.round(n / 1000)}K` : String(n)
}

export function readingText(p: ReadingProgress): string {
  const left = p.secondsLeft === null ? '' : p.secondsLeft >= 90 ? `, about ${Math.round(p.secondsLeft / 60)} min left` : `, about ${p.secondsLeft} s left`
  return `Reading the chat: ${compact(p.read)} of ${compact(p.total)} tokens (${p.percent}%)${left}`
}
