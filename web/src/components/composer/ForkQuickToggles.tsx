/**
 * Fork: the composer "+" menu's quick switches. Approval mode (Ask /
 * Partial / Auto, like a permission mode) and web access, saved at once to
 * the server's `fork.yaml` (the same values as Settings → Blocked files).
 */
import { useEffect, useState } from 'react'
import { Globe, ShieldCheck } from 'lucide-react'

import { MENU_ITEM_CLASS, MENU_SEPARATOR_CLASS } from '@/components/ui/menu-styles'
import { forkPolicyCall, type ForkPolicy, type Mode } from '@/components/settings/ForkPolicySection'
import { cn } from '@/lib/utils'

const LABELS: Record<Mode, string> = { ask: 'Ask', partial: 'Partial', auto: 'Auto' }

export function ForkQuickToggles({ touch }: { touch: boolean }) {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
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
    </>
  )
}
