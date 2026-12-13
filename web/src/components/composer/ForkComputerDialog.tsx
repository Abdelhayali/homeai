/**
 * Fork: "Models & computer". Load a model on the DualGPU launcher and watch
 * the computer: GPUs (VRAM, load, temperature, power), RAM and CPU. Works on
 * the phone too: the server relays to the launcher (`/api/fork/launcher/*`).
 */
import { useCallback, useEffect, useState } from 'react'
import { Cpu, Loader2, MemoryStick, Square } from 'lucide-react'

import { apiBaseUrl } from '@/api/base-url'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { cn } from '@/lib/utils'

interface Gpu { name: string; used: number; total: number; util: number; temp: number | null; power: number | null; power_limit: number | null }
interface SlotState { slot: number; model: string | null; preset: string | null; health: string | null }
interface Status {
  slots?: SlotState[]
  model: string | null
  preset: string | null
  kernel: string | null
  health: string | null
  uptime: number
  gpu?: { gpus?: Gpu[] }
  sys?: { ram_total?: number; ram_used?: number; cpu?: number; cpu_threads?: number; model_ram?: number } | null
  download?: { active?: boolean; text?: string; pct?: number } | null
}
interface Preset { id: string; name: string; kernel: string; bench?: string }
interface Model { id: string; name: string; desc?: string; installed: boolean; presets: Preset[] }

async function call<T>(path: string, body?: unknown): Promise<T> {
  const res = await fetch(`${apiBaseUrl()}/fork/launcher/${path}`, {
    method: body === undefined ? 'GET' : 'POST',
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  const v = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error((v as { detail?: string }).detail ?? `HTTP ${res.status}`)
  return v as T
}

const gb = (b?: number) => (b ? (b / 1024 ** 3).toFixed(1) : '0')

function Bar({ value, max, label, sub }: { value: number; max: number; label: string; sub?: string }) {
  const pct = max > 0 ? Math.min(100, Math.round((value / max) * 100)) : 0
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-baseline justify-between gap-2 text-xs">
        <span className="truncate font-medium">{label}</span>
        <span className="shrink-0 text-(--color-text-muted)">{sub}</span>
      </div>
      <div className="h-1.5 overflow-hidden rounded-full bg-(--bg-key)">
        <div className={cn('h-full rounded-full', pct > 90 ? 'bg-red-500' : pct > 70 ? 'bg-amber-500' : 'bg-emerald-500')} style={{ width: `${pct}%` }} />
      </div>
    </div>
  )
}

export function ForkComputerDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [status, setStatus] = useState<Status | null>(null)
  const [models, setModels] = useState<Model[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [pick, setPick] = useState<Record<string, string>>({})
  const [slot, setSlot] = useState(0)

  const refresh = useCallback(() => {
    call<Status>('status').then((s) => { setStatus(s); setError(null) }, (e: Error) => setError(e.message))
  }, [])
  useEffect(() => {
    if (!open) return
    refresh()
    call<{ models: Model[] }>('models').then((m) => setModels(m.models), (e: Error) => setError(e.message))
    const t = window.setInterval(refresh, 3000)
    return () => window.clearInterval(t)
  }, [open, refresh])

  const load = async (m: Model) => {
    const p = m.presets.find((x) => x.id === pick[m.id]) ?? m.presets[0]
    if (!p) return
    setBusy(m.id)
    try {
      await call('start', { id: m.id, preset: p.id, kernel: p.kernel, slot })
      refresh()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(null)
    }
  }
  const stop = async (n: number) => {
    setBusy('stop')
    try { await call('stop', { slot: n }); refresh() } catch (e) { setError(e instanceof Error ? e.message : String(e)) } finally { setBusy(null) }
  }

  const slots: SlotState[] = status?.slots ?? [{ slot: 0, model: status?.model ?? null, preset: status?.preset ?? null, health: status?.health ?? null }]
  const inSlot = slots.find((x) => x.slot === slot)
  const sys = status?.sys
  const gpus = status?.gpu?.gpus ?? []
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[85vh] min-w-0 overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Models &amp; computer</DialogTitle>
          <DialogDescription>Two models can run at once (Model 1 and Model 2). Loading a model replaces the one in the slot you pick.</DialogDescription>
        </DialogHeader>
        {error && <p className="rounded-sm bg-red-500/10 px-3 py-2 text-xs text-red-500">{error}</p>}

        <section className="flex flex-col gap-3" data-fork-status="">
          {[0, 1].map((n) => {
            const x = slots.find((y) => y.slot === n)
            return (
              <div key={n} className="flex items-center justify-between gap-2 text-sm">
                <span className="min-w-0 truncate">
                  <span className="font-medium">Model {n + 1}: </span>
                  {x?.model ? <><b>{x.model}</b> <span className="text-(--color-text-muted)">{x.preset}</span></> : <span className="text-(--color-text-muted)">nothing loaded</span>}
                </span>
                <span className="flex shrink-0 items-center gap-1">
                  {x?.model ? <span className={cn('rounded px-2 py-0.5 text-meta', x.health === 'ready' ? 'bg-emerald-500/15 text-emerald-600' : 'bg-(--bg-key) text-(--color-text-muted)')}>{x.health ?? '…'}</span> : null}
                  {x?.model ? (
                    <Button type="button" size="xs" variant="subtle" onClick={() => { void stop(n) }} disabled={busy !== null} aria-label={`Stop Model ${n + 1}`}>
                      <Square size={12} />
                    </Button>
                  ) : null}
                </span>
              </div>
            )
          })}
          {status?.download?.active && <p className="text-xs text-(--color-text-muted)">Downloading: {status.download.text ?? ''}</p>}
          {gpus.map((g, i) => (
            <Bar
              key={i}
              label={`GPU ${i}: ${g.name}`}
              value={g.used}
              max={g.total}
              sub={`${(g.used / 1024).toFixed(1)}/${(g.total / 1024).toFixed(1)} GB · ${g.util}% · ${g.temp ?? '-'}°C · ${Math.round(g.power ?? 0)}W`}
            />
          ))}
          {sys?.ram_total ? (
            <Bar label="RAM" value={sys.ram_used ?? 0} max={sys.ram_total} sub={`${gb(sys.ram_used)}/${gb(sys.ram_total)} GB${sys.model_ram ? ` · model ${gb(sys.model_ram)} GB` : ''}`} />
          ) : null}
          {sys?.cpu !== undefined && <Bar label="CPU" value={sys.cpu} max={100} sub={`${sys.cpu}% · ${sys.cpu_threads ?? ''} threads`} />}
        </section>

        <section className="mt-2 flex flex-col gap-2" data-fork-models="">
          <div className="flex items-center justify-between gap-2">
            <h3 className="flex items-center gap-1.5 text-sm font-medium"><Cpu size={14} /> Models</h3>
            <div className="flex items-center gap-1 text-xs" role="radiogroup" aria-label="Load into">
              <span className="text-(--color-text-muted)">Load into</span>
              {[0, 1].map((n) => (
                <button key={n} type="button" role="radio" aria-checked={slot === n} onClick={() => setSlot(n)}
                  className={cn('rounded px-2 py-0.5', slot === n ? 'bg-(--color-text) text-(--bg-page)' : 'bg-(--bg-key)')}>
                  Model {n + 1}
                </button>
              ))}
            </div>
          </div>
          {!models && !error && <p className="text-xs text-(--color-text-muted)"><Loader2 size={12} className="inline animate-spin" /> Loading…</p>}
          {models?.map((m) => {
            const running = inSlot?.model === m.id
            return (
              <div key={m.id} className={cn('flex flex-col gap-1.5 rounded-sm border border-(--color-border) px-3 py-2', running && 'border-emerald-500/60')}>
                <div className="flex items-center justify-between gap-2">
                  <span className="min-w-0 truncate text-sm font-medium" title={m.desc}>{m.name}</span>
                  {!m.installed && <span className="shrink-0 text-meta text-(--color-text-muted)">not downloaded</span>}
                </div>
                <div className="flex items-center gap-2">
                  <select
                    className="min-w-0 flex-1 rounded-sm border border-(--color-border) bg-(--bg-page) px-2 py-1 text-xs"
                    value={pick[m.id] ?? (running && inSlot?.preset ? inSlot.preset : m.presets[0]?.id) ?? ''}
                    onChange={(e) => setPick({ ...pick, [m.id]: e.target.value })}
                  >
                    {m.presets.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
                  </select>
                  <Button type="button" variant="primary" disabled={busy !== null || !m.installed || m.presets.length === 0} onClick={() => { void load(m) }}>
                    {busy === m.id ? <Loader2 size={14} className="animate-spin" /> : <MemoryStick size={14} />} {running ? 'Reload' : 'Load'}
                  </Button>
                </div>
              </div>
            )
          })}
        </section>
      </DialogContent>
    </Dialog>
  )
}

/** Mounted once in the chat view; the + menu opens it with a window event. */
export function ForkComputerDialogHost() {
  const [open, setOpen] = useState(false)
  useEffect(() => {
    const show = () => setOpen(true)
    window.addEventListener('fork-open-computer', show)
    return () => window.removeEventListener('fork-open-computer', show)
  }, [])
  return <ForkComputerDialog open={open} onOpenChange={setOpen} />
}
