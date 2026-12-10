/**
 * Fork: Settings → Blocked files → Computer. The computer's role:
 * - Main: this PC runs the model (DualGPU launcher). A laptop types this PC's address and key to use it.
 * - Online access: Rafiq runs here (agents, terminal, files on this computer) but the model and the
 *   model list come from the main PC, through its relay (`/llm`, `/launcher`, see relay-server/src/online.rs).
 * Saved in `fork.yaml` (`role`, `main_url`, `main_key`) through GET/PUT /settings/fork-policy.
 */
import { useEffect, useState } from 'react'

import { forkPolicyCall, type ForkPolicy } from '@/components/settings/ForkPolicySection'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { PanelSection } from '@/components/ui/panel-section'
import { errorMessage } from '@/utils/errors'

export function ForkComputerSection() {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [url, setUrl] = useState('')
  const [key, setKey] = useState('')
  const [saved, setSaved] = useState<string | null>(null)
  const [showKey, setShowKey] = useState(false)

  useEffect(() => {
    forkPolicyCall('GET').then(
      (p) => {
        setPolicy(p)
        setUrl(p.main_url ?? '')
      },
      (e) => setError(errorMessage(e)),
    )
  }, [])

  const save = (next: Partial<ForkPolicy> & { renew_online_key?: boolean }, note?: string) => {
    setError(null)
    setSaved(null)
    forkPolicyCall('PUT', next).then(
      (p) => {
        setPolicy(p)
        setUrl(p.main_url ?? '')
        setKey('')
        if (note) setSaved(note)
      },
      (e) => setError(errorMessage(e)),
    )
  }

  const copy = (text: string, what: string) => {
    void navigator.clipboard?.writeText(text).then(() => setSaved(`${what} copied.`))
  }

  const online = policy?.role === 'online'

  return (
    <PanelSection
      title="Computer"
      description="Main: this PC runs the model. Online access: Rafiq runs on this computer (its own terminal and files) and uses the main PC's model over the internet."
    >
      {policy === null && !error ? <p className="text-sm opacity-70">Loading…</p> : null}
      {policy ? (
        <div className="flex flex-col gap-3">
          <label className="flex cursor-pointer items-start gap-2">
            <input type="radio" name="fork-role" className="mt-1" checked={!online} onChange={() => save({ role: 'main' })} />
            <span>
              <span className="font-medium">Main</span>
              <span className="block text-sm opacity-70">The model runs on this PC (DualGPU launcher).</span>
            </span>
          </label>
          <label className="flex cursor-pointer items-start gap-2">
            <input type="radio" name="fork-role" className="mt-1" checked={online} onChange={() => save({ role: 'online' })} />
            <span>
              <span className="font-medium">Online access</span>
              <span className="block text-sm opacity-70">Use the main PC's model. Agents, terminal and files stay on this computer.</span>
            </span>
          </label>

          {!online ? (
            <div className="flex flex-col gap-2 rounded-md border p-3">
              <p className="text-sm opacity-80">On the laptop choose Online access and type these two:</p>
              <div className="text-sm">
                <span className="font-medium">Address</span>
                <div className="flex items-center gap-2">
                  <code className="min-w-0 flex-1 truncate">{policy.online_address || 'No relay address yet (start the relay: START-RELAY.bat)'}</code>
                  {policy.online_address ? (
                    <Button size="sm" variant="subtle" onClick={() => copy(policy.online_address ?? '', 'Address')}>
                      Copy
                    </Button>
                  ) : null}
                </div>
              </div>
              <div className="text-sm">
                <span className="font-medium">Key</span>
                <div className="flex items-center gap-2">
                  <code className="min-w-0 flex-1 truncate">{showKey ? policy.online_key : '••••••••••••••••'}</code>
                  <Button size="sm" variant="subtle" onClick={() => setShowKey((v) => !v)}>
                    {showKey ? 'Hide' : 'Show'}
                  </Button>
                  <Button size="sm" variant="subtle" onClick={() => copy(policy.online_key ?? '', 'Key')}>
                    Copy
                  </Button>
                </div>
              </div>
              <div>
                <Button size="sm" variant="subtle" onClick={() => save({ renew_online_key: true }, 'New key made. Laptops need the new key.')}>
                  New key
                </Button>
              </div>
            </div>
          ) : (
            <div className="flex flex-col gap-2 rounded-md border p-3">
              <label className="text-sm font-medium" htmlFor="fork-main-url">
                Main PC address
              </label>
              <Input id="fork-main-url" placeholder="https://….trycloudflare.com" value={url} onChange={(e) => setUrl(e.target.value)} />
              <label className="text-sm font-medium" htmlFor="fork-main-key">
                Key {policy.main_key_set ? <span className="opacity-60">(saved; type a new one to change it)</span> : null}
              </label>
              <Input id="fork-main-key" type="password" placeholder={policy.main_key_set ? '••••••••' : 'Key from the main PC'} value={key} onChange={(e) => setKey(e.target.value)} />
              <div>
                <Button size="sm" variant="primary" onClick={() => save(key ? { main_url: url, main_key: key } : { main_url: url }, 'Saved. The model list now comes from the main PC.')}>
                  Save
                </Button>
              </div>
            </div>
          )}
        </div>
      ) : null}
      {saved ? <p className="text-sm text-green-700">{saved}</p> : null}
      {error ? <p className="text-sm text-red-600">{error}</p> : null}
    </PanelSection>
  )
}
