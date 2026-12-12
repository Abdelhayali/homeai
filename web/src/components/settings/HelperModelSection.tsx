/**
 * Fork: Settings > Model API > Two models. Load a model into the launcher's Model 1 or Model 2 slot (from the PC or the
 * phone) and pick the helper model: the lead agent works on the chat's model, the helpers it starts (the `team` tool)
 * run on the helper model, so both models work on the same project at once. Duo chat uses the same two models.
 */
import { useEffect, useState } from 'react'

import { forkPolicyCall, type ForkPolicy } from '@/components/settings/ForkPolicySection'
import { Button } from '@/components/ui/button'
import { PanelRow } from '@/components/ui/panel-row'
import { PanelSection } from '@/components/ui/panel-section'
import { launcherCatalog, launcherStart, launcherStatus, launcherStop, loadedModels, type CatalogModel, type Slot } from '@/lib/pc-models'

const select = 'max-w-[15rem] min-w-0 rounded-md border border-(--color-border) bg-(--bg-card) px-2 py-1 text-sm'

export function HelperModelSection() {
  const [policy, setPolicy] = useState<ForkPolicy | null>(null)
  const [models, setModels] = useState<string[]>([])
  const [slots, setSlots] = useState<Slot[]>([])
  const [catalog, setCatalog] = useState<CatalogModel[]>([])
  const [pick, setPick] = useState<{ id: string; preset: string }[]>([{ id: '', preset: '' }, { id: '', preset: '' }])
  const [busy, setBusy] = useState(-1)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let stop = false
    const refresh = () => {
      loadedModels().then((m) => { if (!stop) setModels(m) }, () => {})
      launcherStatus().then((s) => { if (!stop) setSlots(s) }, () => {})
    }
    forkPolicyCall('GET').then((p) => { if (!stop) setPolicy(p) }, (e: unknown) => setError(String(e)))
    launcherCatalog().then((c) => {
      if (stop) return
      setCatalog(c)
      const first = { id: c[0]?.id ?? '', preset: c[0]?.presets[0]?.id ?? '' }
      setPick([first, first])
    }, (e: unknown) => setError(`Cannot reach the launcher: ${e instanceof Error ? e.message : String(e)}`))
    refresh()
    const t = setInterval(refresh, 5000)
    return () => {
      stop = true
      clearInterval(t)
    }
  }, [])

  if (policy?.role === 'online') return null
  const current = policy?.helper_model ?? ''
  const options = [...new Set([...models.map((m) => `local:${m}`), ...(current ? [current] : [])])]
  const save = (helper_model: string) => {
    setError(null)
    forkPolicyCall('PUT', { helper_model }).then(setPolicy, (e: unknown) => setError(String(e)))
  }
  const act = (i: number, f: () => Promise<void>) => {
    setBusy(i)
    setError(null)
    f().catch((e: unknown) => setError(e instanceof Error ? e.message : String(e))).finally(() => setBusy(-1))
  }

  const loader = (i: number) => {
    const slot = slots.find((s) => s.slot === i)
    const p = pick[i]
    const model = catalog.find((m) => m.id === p.id)
    const set = (v: { id: string; preset: string }) => setPick(pick.map((x, j) => (j === i ? v : x)))
    return (
      <PanelRow
        key={i}
        label={`Model ${i + 1}`}
        description={slot?.model ? `Loaded: ${slot.model} (${slot.preset}), ${slot.health}.` : 'Nothing loaded. Pick a model and option, then Load (it uses the GPU the option names).'}
      >
        <div className="flex flex-col items-end gap-1">
          <select className={select} value={p.id} onChange={(e) => set({ id: e.target.value, preset: catalog.find((m) => m.id === e.target.value)?.presets[0]?.id ?? '' })}>
            {catalog.map((m) => <option key={m.id} value={m.id}>{m.name || m.id}</option>)}
          </select>
          <select className={select} value={p.preset} onChange={(e) => set({ ...p, preset: e.target.value })}>
            {(model?.presets ?? []).map((x) => <option key={x.id} value={x.id}>{x.id}</option>)}
          </select>
          <div className="flex gap-1">
            <Button type="button" size="xs" variant="primary" disabled={busy >= 0 || !p.preset} onClick={() => act(i, () => launcherStart(i, p.id, p.preset, model?.presets.find((x) => x.id === p.preset)?.kernel))}>
              {busy === i ? 'Working…' : 'Load'}
            </Button>
            <Button type="button" size="xs" variant="subtle" disabled={busy >= 0 || !slot?.model} onClick={() => act(i, () => launcherStop(i))}>Unload</Button>
          </div>
        </div>
      </PanelRow>
    )
  }

  return (
    <PanelSection title="Two models" flush>
      {[0, 1].map(loader)}
      <PanelRow
        label="Helper model"
        description="Helpers the agent starts run on this model while the main agent keeps working on the chat's model."
      >
        <select className={select} value={current} onChange={(e) => save(e.target.value)}>
          <option value="">Same as the chat</option>
          {options.map((m) => <option key={m} value={m}>{m.replace(/^local:/, '')}</option>)}
        </select>
      </PanelRow>
      {error ? <p role="alert" className="px-4 py-2 text-sm text-(--accent-orange-text)">{error}</p> : null}
    </PanelSection>
  )
}
