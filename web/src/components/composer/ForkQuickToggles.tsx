/**
 * Fork: the composer "+" menu's quick switches. Approval mode (Ask /
 * Partial / Auto, like a permission mode) and web access, saved at once to
 * the server's `fork.yaml` (the same values as Settings → Blocked files).
 */
import { useEffect, useState } from 'react'
import { BookUser, Brain, Mail, Cpu, Folder, Globe, Languages, ShieldCheck, Volume2 } from 'lucide-react'

import { MENU_ITEM_CLASS, MENU_SEPARATOR_CLASS } from '@/components/ui/menu-styles'
import { forkPolicyCall, type ForkPolicy, type Mode } from '@/components/settings/ForkPolicySection'
import { cn } from '@/lib/utils'
import { APP_EVENTS, dispatchAppEvent } from '@/lib/app-events'
import { setVoiceSettings, voiceSettings, type VoiceLang } from '@/lib/fork-voice'
import { useUIStore } from '@/stores/useUIStore'

const LABELS: Record<Mode, string> = { ask: 'Ask', partial: 'Partial', auto: 'Auto' }

const LANGS: Record<VoiceLang, string> = { auto: 'Auto', ar: 'عربي', en: 'EN' }

export function ForkQuickToggles({ touch, workspace }: { touch: boolean; workspace?: string | null }) {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
  const [voice, setVoice] = useState(voiceSettings)
  const saveVoice = (next: Partial<typeof voice>) => {
    setVoiceSettings(next)
    setVoice(voiceSettings())
  }
  const folderName = workspace ? workspace.replace(/[\/]+$/, '').split(/[\/]/).pop() : null
  useEffect(() => {
    forkPolicyCall('GET').then(setPolicy, () => setPolicy(null))
  }, [])
  if (!policy) return null
  const save = (next: Partial<ForkPolicy>) => {
    setPolicy({ ...policy, ...next })
    forkPolicyCall('PUT', next).then(setPolicy, () => {})
  }
  const row = cn(MENU_ITEM_CLASS, touch && 'min-h-(--phone-control) text-sm')
  const web = policy.web_access ?? true
  const memory = policy.memory_update ?? true
  const pill = (on: boolean) => cn('rounded px-2 py-0.5 text-meta', on ? 'bg-(--bg-key) text-(--color-text)' : 'text-(--color-text-muted) hover:text-(--color-text)')
  return (
    <>
      <div className={MENU_SEPARATOR_CLASS} role="separator" />
      <div className={cn(row, 'cursor-default')} data-fork-approvals="">
        <ShieldCheck size={14} aria-hidden="true" />
        <span>Approvals</span>
        <span className="ml-auto flex gap-1" role="radiogroup" aria-label="Approvals">
          {(Object.keys(LABELS) as Mode[]).map((m) => (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={policy.approvals === m}
              onClick={() => save({ approvals: m })}
              className={cn(
                'rounded px-2 py-0.5 text-meta',
                policy.approvals === m ? 'bg-(--bg-key) text-(--color-text)' : 'text-(--color-text-muted) hover:text-(--color-text)',
              )}
            >
              {LABELS[m]}
            </button>
          ))}
        </span>
      </div>
      <button type="button" className={row} role="switch" aria-checked={web} onClick={() => save({ web_access: !web })}>
        <Globe size={14} aria-hidden="true" />
        Web access
        <span className={cn('ml-auto text-meta', web ? 'text-(--color-text)' : 'text-(--color-text-muted)')}>{web ? 'On' : 'Off'}</span>
      </button>
      <button type="button" className={row} data-fork-computer="" onClick={() => { useUIStore.getState().closePlusMenu(); window.dispatchEvent(new Event('fork-open-computer')) }}>
        <Cpu size={14} aria-hidden="true" />
        Models &amp; computer
        <span className="ml-auto text-meta text-(--color-text-muted)">GPU · RAM · CPU</span>
      </button>
      <button type="button" className={row} data-fork-assistant="" onClick={() => { useUIStore.getState().closePlusMenu(); window.dispatchEvent(new Event('fork-open-assistant')) }}>
        <Mail size={14} aria-hidden="true" />
        Assistant
        <span className="ml-auto text-meta text-(--color-text-muted)">email · calendar</span>
      </button>
      <button type="button" className={row} data-fork-memory="" onClick={() => { useUIStore.getState().closePlusMenu(); window.dispatchEvent(new Event('fork-open-memory')) }}>
        <BookUser size={14} aria-hidden="true" />
        Memory
        <span className="ml-auto text-meta text-(--color-text-muted)">what it knows about me</span>
      </button>
      <button type="button" className={row} role="switch" aria-checked={memory} onClick={() => save({ memory_update: !memory })}>
        <Brain size={14} aria-hidden="true" />
        Update memory after each reply
        <span className={cn('ml-auto text-meta', memory ? 'text-(--color-text)' : 'text-(--color-text-muted)')}>{memory ? 'On' : 'Off'}</span>
      </button>
      <button
        type="button"
        className={row}
        data-fork-work-folder=""
        title={workspace ?? undefined}
        onClick={() => { useUIStore.getState().closePlusMenu(); dispatchAppEvent(APP_EVENTS.openWorkspace) }}
      >
        <Folder size={14} aria-hidden="true" />
        Work folder
        <span className="ml-auto max-w-[10rem] truncate text-meta text-(--color-text-muted)">{folderName ?? 'Choose…'}</span>
      </button>
      <button type="button" className={row} role="switch" aria-checked={voice.read} onClick={() => saveVoice({ read: !voice.read })}>
        <Volume2 size={14} aria-hidden="true" />
        Read replies aloud
        <span className={cn('ml-auto text-meta', voice.read ? 'text-(--color-text)' : 'text-(--color-text-muted)')}>{voice.read ? 'On' : 'Off'}</span>
      </button>
      <div className={cn(row, 'cursor-default')}>
        <Languages size={14} aria-hidden="true" />
        <span>Voice language</span>
        <span className="ml-auto flex gap-1" role="radiogroup" aria-label="Voice language">
          {(Object.keys(LANGS) as VoiceLang[]).map((l) => (
            <button key={l} type="button" role="radio" aria-checked={voice.lang === l} onClick={() => saveVoice({ lang: l })} className={pill(voice.lang === l)}>
              {LANGS[l]}
            </button>
          ))}
        </span>
      </div>
    </>
  )
}
