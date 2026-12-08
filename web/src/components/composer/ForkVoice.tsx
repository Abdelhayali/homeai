/**
 * Fork: the composer's microphone button and the hook that reads a finished
 * reply aloud (see `lib/fork-voice.ts`).
 */
import { useEffect, useRef, useState } from 'react'
import { Loader2, Mic, Square } from 'lucide-react'

import { isRecording, listen, serverTranscribe, speak, stopRecording, stopSpeaking, voiceSettings } from '@/lib/fork-voice'
import { useAgentStore } from '@/stores/useAgentStore'
import { useToastStore } from '@/stores/useToastStore'
import { cn } from '@/lib/utils'

export function ForkMicButton({ onText, disabled }: { onText: (text: string) => void; disabled?: boolean }) {
  const [state, setState] = useState<'idle' | 'listening' | 'working'>('idle')
  useEffect(() => {
    const sync = () => { if (state === 'listening' && !isRecording()) setState('working') }
    window.addEventListener('fork-voice-settings', sync)
    return () => window.removeEventListener('fork-voice-settings', sync)
  }, [state])
  const click = async () => {
    if (state === 'listening' && isRecording()) {
      stopRecording()
      return
    }
    if (state !== 'idle') return
    stopSpeaking()
    setState('listening')
    try {
      const text = await listen(voiceSettings().lang, serverTranscribe)
      if (text) onText(text)
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      if (!/no speech|cancel/i.test(msg)) useToastStore.getState().push({ tone: 'error', title: 'Voice', description: msg })
    } finally {
      setState('idle')
    }
  }
  const Icon = state === 'working' ? Loader2 : state === 'listening' ? Square : Mic
  return (
    <button
      type="button"
      data-fork-mic=""
      aria-label={state === 'listening' ? 'Stop recording' : 'Speak a message'}
      title="Speak (Arabic or English)"
      disabled={disabled}
      onClick={() => { void click() }}
      className={cn(
        'flex size-8 shrink-0 items-center justify-center rounded-full text-(--color-text-muted) hover:text-(--color-text)',
        state === 'listening' && 'bg-red-500/15 text-red-500',
      )}
    >
      <Icon size={16} className={state === 'working' ? 'animate-spin' : undefined} aria-hidden="true" />
    </button>
  )
}

/** Reads the lead agent's reply aloud when a turn ends (if switched on). */
export function useForkReadAloud(isWorking: boolean) {
  const was = useRef(isWorking)
  useEffect(() => {
    const ended = was.current && !isWorking
    was.current = isWorking
    if (!ended || !voiceSettings().read) return
    const st = useAgentStore.getState()
    const lead = st.leadName ? st.agentStreams[st.leadName] : undefined
    if (!lead) return
    const blocks = lead.blocks
    const parts: string[] = []
    for (let i = blocks.length - 1; i >= 0; i--) {
      const b = blocks[i]
      if (b.type === 'user') break
      if (b.type === 'text' && b.content) parts.unshift(b.content)
    }
    if (parts.length) speak(parts.join('\n\n'))
  }, [isWorking])
}
