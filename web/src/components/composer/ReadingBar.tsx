/**
 * ReadingBar (fork) — while a local model reads the chat before it writes,
 * one line above the composer: "Reading the chat: 12,288 of 53,958 tokens ·
 * 23% · 183 tok/s · about 4 min left". It comes from the model server's
 * ``prompt_progress`` (Strata, llama-server) and goes away with the call's
 * first output, the end of the turn, or when no update came for 30 s.
 */
import { useEffect, useState } from 'react'
import { useAgentStore } from '@/stores/useAgentStore'
import { isLeadWorking } from '@/stores/useAgentStore/run-state'
import type { PromptProgress } from '@/stores/useAgentStore/types'
import { SessionStatusMark } from '@/components/Sidebar/SessionStatusMark'

const STALE_MS = 30_000

function left(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return ''
  if (seconds < 60) return `about ${Math.max(1, Math.round(seconds))} s left`
  return `about ${Math.round(seconds / 60)} min left`
}

/** The line's text, or null when there is nothing to show. */
export function readingLabel(p: PromptProgress | null | undefined, now: number): string | null {
  if (!p || p.total <= 0 || p.processed >= p.total || now - p.at > STALE_MS) return null
  const fmt = (n: number) => n.toLocaleString('en-US')
  const pct = Math.min(99, Math.floor((p.processed / p.total) * 100))
  const read = Math.max(0, p.processed - p.cache)
  const tps = p.timeMs > 0 ? read / (p.timeMs / 1000) : 0
  const parts = [`Reading the chat: ${fmt(p.processed)} of ${fmt(p.total)} tokens`, `${pct}%`]
  if (tps > 0) {
    parts.push(`${Math.round(tps)} tok/s`)
    const rest = left((p.total - p.processed) / tps)
    if (rest) parts.push(rest)
  }
  if (p.cache > 0) parts.push(`${fmt(p.cache)} reused`)
  return parts.join(' · ')
}

export function ReadingBar() {
  const working = useAgentStore(isLeadWorking)
  const progress = useAgentStore((s) => (s.leadName ? s.agentStreams[s.leadName]?.promptProgress : null))
  const [now, setNow] = useState(() => Date.now())
  const active = working && !!progress

  useEffect(() => {
    if (!active) return
    const id = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(id)
  }, [active])

  const label = active ? readingLabel(progress, Math.max(now, progress?.at ?? 0)) : null
  if (!label) return null
  return (
    <div data-reading-bar="" className="oa-fade-in flex min-w-0 items-center gap-2 px-3 pb-1 text-meta text-(--color-text-muted) tabular-nums">
      <SessionStatusMark status="running" label="Reading" />
      <span className="min-w-0 truncate">{label}</span>
    </div>
  )
}
