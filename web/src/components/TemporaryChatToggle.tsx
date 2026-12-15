import { Timer } from 'lucide-react'
import { selectionHapticFeedback } from '@/lib/haptics'
import { isTemporarySession, useTemporaryChat } from '@/lib/temporary-chat'
import { useAgentStore } from '@/stores/useAgentStore'
import { cn } from '@/lib/utils'

const HINT = 'Temporary chat: not kept, no memory. It is deleted when you leave it.'

/**
 * Fork: Temporary on the run deck. On the new-chat draft a tap switches the
 * next chat to temporary (selection fill while on); in a temporary chat it
 * stays lit as a reminder and does nothing. Hidden in a normal chat.
 */
export function TemporaryChatToggle() {
  const sessionId = useAgentStore((s) => s.sessionId)
  const draft = useTemporaryChat((s) => s.draft)
  const ids = useTemporaryChat((s) => s.ids)
  const setDraft = useTemporaryChat((s) => s.setDraft)
  // `ids` read so the chip follows adopt / remove.
  const inTemporary = ids.length > 0 && isTemporarySession(sessionId)
  if (sessionId && !inTemporary) return null
  const on = inTemporary || draft
  return (
    <button
      type="button"
      aria-label={inTemporary ? HINT : on ? 'Temporary chat on. Turn off' : 'Temporary chat off. Turn on'}
      aria-pressed={on}
      title={HINT}
      aria-disabled={inTemporary || undefined}
      onClick={() => {
        if (inTemporary) return
        selectionHapticFeedback()
        setDraft(!draft)
      }}
      className={cn(
        'relative touch-hit inline-flex shrink-0 items-center gap-1 rounded-sm px-2 text-xs font-medium whitespace-nowrap select-none',
        'h-8 md:h-7 pointer-coarse:h-9 phone:text-subhead',
        'transition-colors duration-(--motion-instant) focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-(--focus-ring)',
        on
          ? 'bg-(--color-fill-selected) text-(--color-text-on-selected)'
          : 'bg-(--bg-key) text-(--color-text-2) hover:text-(--color-text)',
        inTemporary ? 'cursor-default' : 'pointer-coarse:active:scale-95 motion-reduce:active:scale-100',
      )}
    >
      <Timer size={14} aria-hidden="true" />
      <span aria-hidden="true" className="hidden md:inline">Temporary</span>
    </button>
  )
}
