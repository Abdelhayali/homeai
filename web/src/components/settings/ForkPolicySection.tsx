/**
 * Fork: Settings → Blocked files → Approvals. Whether file edits and shell
 * commands wait for Apply / Cancel (`ask`, `partial`, `auto`) and whether the
 * agent is locked inside the project folder. Saved at once to the server's
 * `fork.yaml` (GET/PUT /settings/fork-policy).
 */
import { useEffect, useState } from 'react'

import { apiBaseUrl } from '@/api/base-url'
import { parseDetailOrThrow } from '@/api/client/_shared'
import { PanelSection } from '@/components/ui/panel-section'
import { errorMessage } from '@/utils/errors'

type Mode = 'ask' | 'partial' | 'auto'
interface ForkPolicy {
  approvals: Mode
  folder_lock: boolean
  relay_url?: string | null
  relay_default?: string
}

const MODES: { id: Mode; label: string; body: string }[] = [
  { id: 'ask', label: 'Ask every time', body: 'Every file edit and every shell command waits for Apply.' },
  { id: 'partial', label: 'Partial', body: 'Edits run at once (Undo works); commands that change things wait for Apply. Read-only commands run.' },
  { id: 'auto', label: 'Auto', body: 'Nothing asks (the original behaviour).' },
]

async function call(method: 'GET' | 'PUT', body?: Partial<ForkPolicy>): Promise<ForkPolicy> {
  const res = await fetch(`${apiBaseUrl()}/settings/fork-policy`, {
    method,
    headers: body ? { 'Content-Type': 'application/json' } : undefined,
    body: body ? JSON.stringify(body) : undefined,
  })
  if (!res.ok) await parseDetailOrThrow(res, `${method} /settings/fork-policy`)
  return res.json()
}

export function ForkPolicySection() {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [relay, setRelay] = useState('')

  useEffect(() => {
    call('GET').then(
      (p) => {
        setPolicy(p)
        setRelay(p.relay_url ?? '')
      },
      (e) => setError(errorMessage(e)),
    )
  }, [])

  const save = (next: Partial<ForkPolicy>) => {
    setError(null)
    call('PUT', next).then(setPolicy, (e) => setError(errorMessage(e)))
  }

  return (
    <PanelSection
      title="Approvals"
      description="What the agent may do without asking you first. Applies from its next action."
    >
      {policy === null && !error ? <p className="text-sm opacity-70">Loading…</p> : null}
      {policy ? (
        <div className="flex flex-col gap-3">
          {MODES.map((m) => (
            <label key={m.id} className="flex cursor-pointer items-start gap-2">
              <input
                type="radio"
                name="fork-approvals"
                className="mt-1"
                checked={policy.approvals === m.id}
                onChange={() => save({ approvals: m.id })}
              />
              <span>
                <span className="font-medium">{m.label}</span>
                <span className="block text-sm opacity-70">{m.body}</span>
              </span>
            </label>
          ))}
          <label className="mt-2 flex cursor-pointer items-start gap-2">
            <input
              type="checkbox"
              className="mt-1"
              checked={policy.folder_lock}
              onChange={(e) => save({ folder_lock: e.target.checked })}
            />
            <span>
              <span className="font-medium">Stay inside the project folder</span>
              <span className="block text-sm opacity-70">
                Files and shell paths outside the folder the session opened are refused.
              </span>
            </span>
          </label>
          <div className="mt-2 flex flex-col gap-1">
            <span className="font-medium">Relay address</span>
            <span className="text-sm opacity-70">
              Your own relay, e.g. a Cloudflare tunnel URL. Empty uses this build's default ({policy.relay_default}).
              Sign out and in again after changing it.
            </span>
            <div className="flex gap-2">
              <input
                type="url"
                className="min-w-0 flex-1 rounded border px-2 py-1"
                placeholder="https://relay.example.com"
                value={relay}
                onChange={(e) => setRelay(e.target.value)}
              />
              <button
                type="button"
                className="rounded border px-3 py-1"
                onClick={() => save({ relay_url: relay.trim() === '' ? null : relay.trim() })}
              >
                Save
              </button>
            </div>
          </div>
        </div>
      ) : null}
      {error ? <p className="text-sm text-red-600">{error}</p> : null}
    </PanelSection>
  )
}
