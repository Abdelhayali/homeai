/**
 * Fork: Settings > Model API > Helper agents. When the launcher runs two models (Model 1 and Model 2), the lead agent
 * works on the chat's model and the helpers it starts (the `team` tool) run on the helper model, so both models work
 * on the same project at the same time: faster, and a second model checks the first.
 */
import { useEffect, useState } from 'react'

import { forkPolicyCall, type ForkPolicy } from '@/components/settings/ForkPolicySection'
import { PanelRow } from '@/components/ui/panel-row'
import { PanelSection } from '@/components/ui/panel-section'
import { listProviderModels } from '@/api/client/settings'

export function HelperModelSection() {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
  const [models, setModels] = useState<string[]>([])
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    forkPolicyCall('GET').then(setPolicy, (e: unknown) => setError(String(e)))
    listProviderModels('local', {}).then((r) => setModels(r.models ?? []), () => setModels([]))
  }, [])

  if (!policy || policy.role === 'online') return null
  const current = policy.helper_model ?? ''
  const options = [...new Set([...models.map((m) => (m.startsWith('local:') ? m : `local:${m}`)), ...(current ? [current] : [])])]

  const save = (helper_model: string) => {
    setError(null)
    forkPolicyCall('PUT', { helper_model }).then(setPolicy, (e: unknown) => setError(String(e)))
  }

  return (
    <PanelSection title="Helper agents" flush>
      <PanelRow
        label="Helper model"
        description="Helpers the agent starts run on this model while the lead keeps working on the chat's model. Load a second model in the launcher (Model 2) to use both at once."
      >
        <select
          className="max-w-[16rem] rounded-md border border-(--color-border) bg-(--bg-card) px-2 py-1 text-sm"
          value={current}
          onChange={(e) => save(e.target.value)}
        >
          <option value="">Same as the chat</option>
          {options.map((m) => (
            <option key={m} value={m}>{m.replace(/^local:/, '')}</option>
          ))}
        </select>
      </PanelRow>
      {error ? <p role="alert" className="px-4 py-2 text-sm text-(--accent-orange-text)">{error}</p> : null}
    </PanelSection>
  )
}
