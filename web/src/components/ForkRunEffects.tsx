/**
 * Fork: what this app does around a running turn of the open chat.
 * - The computer stays awake while the agent works (desktop app).
 * - A short sound when the turn finishes (off unless turned on).
 * - While a local model reads a long chat before its first word, a line
 *   says how far it is and about how long is left.
 * Each has a switch in Settings → General.
 */
import { useEffect, useRef, useState } from 'react'
import { getPlatform } from '@/hooks/use-platform'
import { readingProgress, readingText, type ReadingProgress } from '@/lib/fork-reading-progress'
import { launcherLog } from '@/lib/pc-models'
import { useAgentStore } from '@/stores/useAgentStore'
import { isRunLive } from '@/stores/useAgentStore/run-state'
import { useForkPrefsStore } from '@/stores/useForkPrefsStore'

async function keepAwake(on: boolean): Promise<void> {
  const { isTauri, os } = getPlatform()
  if (!isTauri || os === 'ios' || os === 'android') return
  try {
    const { invoke } = await import('@tauri-apps/api/core')
    await invoke('fork_keep_awake', { on })
  } catch {
    // An older desktop shell has no such command.
  }
}

/** Two soft notes, a fifth apart. */
export function playDoneSound(): void {
  try {
    const Ctx = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
    if (!Ctx) return
    const ctx = new Ctx()
    const now = ctx.currentTime
    for (const [i, hz] of [660, 990].entries()) {
      const osc = ctx.createOscillator()
      const gain = ctx.createGain()
      osc.type = 'sine'
      osc.frequency.value = hz
      const at = now + i * 0.16
      gain.gain.setValueAtTime(0.0001, at)
      gain.gain.exponentialRampToValueAtTime(0.12, at + 0.02)
      gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.45)
      osc.connect(gain).connect(ctx.destination)
      osc.start(at)
      osc.stop(at + 0.5)
    }
    setTimeout(() => { void ctx.close() }, 1200)
  } catch {
    // No sound device, or the page may not play yet.
  }
}

export function ForkRunEffects() {
  const sessionId = useAgentStore((s) => s.sessionId)
  const working = useAgentStore((s) => isRunLive(s.sessionRun))
  const wantAwake = useForkPrefsStore((s) => s.keepAwake)
  const wantSound = useForkPrefsStore((s) => s.doneSound)
  const wantProgress = useForkPrefsStore((s) => s.readingProgress)
  const last = useRef({ sessionId, working })
  const [progress, setProgress] = useState<ReadingProgress | null>(null)

  // The sound: only for a turn that ends while its chat stays open.
  useEffect(() => {
    const prev = last.current
    last.current = { sessionId, working }
    if (prev.sessionId === sessionId && prev.working && !working && wantSound) playDoneSound()
  }, [sessionId, working, wantSound])

  // Awake: said again every minute, so a closed page lets the computer sleep.
  useEffect(() => {
    if (!working || !wantAwake) return
    void keepAwake(true)
    const timer = setInterval(() => { void keepAwake(true) }, 60_000)
    return () => {
      clearInterval(timer)
      void keepAwake(false)
    }
  }, [working, wantAwake])

  // Reading progress of the model server.
  useEffect(() => {
    if (!working || !wantProgress) {
      setProgress(null)
      return
    }
    let stopped = false
    const { os } = getPlatform()
    const everyMs = os === 'ios' || os === 'android' ? 5000 : 2500
    const tick = async () => {
      try {
        const p = readingProgress(await launcherLog())
        if (!stopped) setProgress(p)
      } catch {
        if (!stopped) setProgress(null)
      }
    }
    void tick()
    const timer = setInterval(() => { void tick() }, everyMs)
    return () => {
      stopped = true
      clearInterval(timer)
    }
  }, [working, wantProgress])

  if (!progress) return null
  return (
    <div role="status" aria-live="off" data-fork-reading="" className="pointer-events-none fixed inset-x-0 top-14 z-40 flex justify-center px-3">
      <div className="max-w-full rounded-full border border-(--color-border) bg-(--bg-page) px-3 py-1 font-mono text-meta tabular-nums text-(--color-text-muted) shadow-sm">
        <span className="block truncate">{readingText(progress)}</span>
        <span aria-hidden="true" className="mt-1 block h-0.5 overflow-hidden rounded-full bg-(--color-border)">
          <span className="block h-full bg-(--logo-signal)" style={{ width: `${progress.percent}%` }} />
        </span>
      </div>
    </div>
  )
}
