/**
 * Fork: Settings → Blocked files → Computer. The computer's role:
 * - Main: this PC runs the model (DualGPU launcher). A laptop types this PC's address and key to use it.
 * - Online access: HomeAI runs here (agents, terminal, files on this computer) but the model and the
 *   model list come from the main PC, through its relay (`/llm`, `/launcher`, see relay-server/src/online.rs).
 * Main also serves the model as an OpenAI-compatible API on HomeAI's own tunnel address (`/llm/v1`, same key;
 * appv3/crates/api/src/routes/online_api.rs), so no separate relay is needed.
 * Saved in `fork.yaml` (`role`, `main_url`, `main_key`) through GET/PUT /settings/fork-policy.
 */
import { useEffect, useState } from 'react'

import { forkPolicyCall, type ForkPolicy } from '@/components/settings/ForkPolicySection'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { PanelSection } from '@/components/ui/panel-section'
import { errorMessage } from '@/utils/errors'
import { getNetworkAccessStatus } from '@/lib/app-network-access'
import { isMobileApp } from '@/lib/mobile-app'
import { apiBaseUrl } from '@/api/base-url'

export function ForkComputerSection() {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [url, setUrl] = useState('')
  const [key, setKey] = useState('')
  const [saved, setSaved] = useState<string | null>(null)
  const [showKey, setShowKey] = useState(false)
  const [tunnel, setTunnel] = useState<string | null>(null)

  const phone = isMobileApp()

  // HomeAI's own Cloudflare address (desktop app); it comes a few seconds after start.
  // On the phone it is the PC address the phone is connected to.
  useEffect(() => {
    if (phone) {
      const base = apiBaseUrl()
      if (/^https?:\/\//.test(base)) setTunnel(base.replace(/\/api\/?$/, '').replace(/\/+$/, ''))
      return
    }
    let stop = false
    const poll = () =>
      getNetworkAccessStatus()
        .then((st) => {
          if (stop) return
          if (st?.public_url) setTunnel(st.public_url.replace(/\/+$/, ''))
          else setTimeout(poll, 3000)
        })
        .catch(() => {})
    poll()
    return () => {
      stop = true
    }
  }, [phone])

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
  const address = tunnel || policy?.online_address || ''   // the live tunnel first: online_address is an old relay override (relay-url.txt)
  const apiBase = address ? `${address.replace(/\/+$/, '')}/llm/v1` : ''

  if (phone) {
    return (
      <PanelSection title="Model API" description="Use the model running on your PC from any app that takes an OpenAI base URL and API key.">
        {policy === null && !error ? <p className="text-sm opacity-70">Loading…</p> : null}
        {policy && online ? <p className="text-sm opacity-70">This PC is set to Online access; open this on the main PC.</p> : null}
        {policy && !online ? (
          <div className="flex flex-col gap-2 text-sm">
            <div>
              <span className="font-medium">API URL</span>
              <div className="flex items-center gap-2">
                <code className="min-w-0 flex-1 break-all">{apiBase || 'Not connected to the PC through its Cloudflare address'}</code>
                {apiBase ? (
                  <Button size="sm" variant="subtle" onClick={() => copy(apiBase, 'API URL')}>
                    Copy
                  </Button>
                ) : null}
              </div>
            </div>
            <div>
              <span className="font-medium">API key</span>
              <div className="flex items-center gap-2">
                <code className="min-w-0 flex-1 break-all">{showKey ? policy.online_key : '••••••••••••••••'}</code>
                <Button size="sm" variant="subtle" onClick={() => setShowKey((v) => !v)}>
                  {showKey ? 'Hide' : 'Show'}
                </Button>
                <Button size="sm" variant="subtle" onClick={() => copy(policy.online_key ?? '', 'API key')}>
                  Copy
                </Button>
              </div>
            </div>
            {address.includes('trycloudflare.com') ? <span className="text-xs opacity-60">The address changes each time HomeAI restarts on the PC.</span> : <span className="text-xs opacity-60">Fixed address: it stays the same after restarts.</span>}
          </div>
        ) : null}
        {saved ? <p className="text-sm text-green-700">{saved}</p> : null}
        {error ? <p className="text-sm text-red-600">{error}</p> : null}
      </PanelSection>
    )
  }

  return (
    <PanelSection
      title="Computer"
      description="Main: this PC runs the model. Online access: HomeAI runs on this computer (its own terminal and files) and uses the main PC's model over the internet."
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
                  <code className="min-w-0 flex-1 truncate">{address || 'No address yet (the Cloudflare tunnel starts a few seconds after HomeAI)'}</code>
                  {address ? (
                    <Button size="sm" variant="subtle" onClick={() => copy(address, 'Address')}>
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
                <Button size="sm" variant="subtle" onClick={() => save({ renew_online_key: true }, 'New key made. Laptops and API apps need the new key.')}>
                  New key
                </Button>
              </div>
              <div className="mt-2 border-t pt-2 text-sm">
                <span className="font-medium">OpenAI-compatible API</span>
                <span className="block opacity-70">Any app that takes an OpenAI base URL and API key can use the model running on this PC. The key is the same one as above.</span>
                <div className="mt-1 flex items-center gap-2">
                  <code className="min-w-0 flex-1 truncate">{apiBase || 'Waiting for the Cloudflare address…'}</code>
                  {apiBase ? (
                    <Button size="sm" variant="subtle" onClick={() => copy(apiBase, 'API URL')}>
                      Copy
                    </Button>
                  ) : null}
                </div>
                {apiBase ? (
                  <div className="mt-1 flex items-center gap-2">
                    <code className="min-w-0 flex-1 truncate opacity-70">{`curl ${apiBase}/models -H "Authorization: Bearer <key>"`}</code>
                    <Button size="sm" variant="subtle" onClick={() => copy(`curl ${apiBase}/chat/completions -H "Authorization: Bearer ${policy.online_key ?? ''}" -H "Content-Type: application/json" -d '{"model":"local","messages":[{"role":"user","content":"Hello"}]}'`, 'Test command')}>
                      Copy test
                    </Button>
                  </div>
                ) : null}
                {address.includes('trycloudflare.com') ? <span className="mt-1 block text-xs opacity-60">The Cloudflare address changes each time HomeAI restarts.</span> : <span className="mt-1 block text-xs opacity-60">Fixed address: it stays the same after restarts.</span>}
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
