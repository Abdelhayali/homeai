/**
 * Fork: "Assistant". Connects the email inbox (IMAP + app password) and the
 * calendar (private iCal link). Once on, the assistant writes on its own:
 * briefings at set times and a heads-up before each meeting, in one
 * "Assistant" chat. It drafts replies into Drafts; it never sends mail.
 * The password and calendar link stay on the computer (only "set" flags
 * come back).
 */
import { useEffect, useState } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { Loader2 } from 'lucide-react'

import { apiBaseUrl } from '@/api/base-url'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'

interface AssistantBody {
  enabled: boolean
  imap_host: string
  imap_port: number
  imap_user: string
  has_password: boolean
  has_calendar: boolean
  briefing_times: string[]
  reminder_minutes: number
  notes: string
  session_id: string
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${apiBaseUrl()}/fork/assistant${path}`, { ...init, headers: { 'Content-Type': 'application/json' } })
  const body = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error((body as { detail?: string }).detail ?? `HTTP ${res.status}`)
  return body as T
}

const input = 'w-full rounded-sm border border-(--color-border) bg-(--bg-page) px-2 py-1.5 text-sm'
const label = 'text-xs text-(--color-text-muted)'

export function ForkAssistantDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const navigate = useNavigate()
  const [cfg, setCfg] = useState<AssistantBody | null>(null)
  const [password, setPassword] = useState('')
  const [ics, setIcs] = useState('')
  const [times, setTimes] = useState('')
  const [busy, setBusy] = useState<'' | 'save' | 'test' | 'brief'>('')
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null)

  useEffect(() => {
    if (!open) return
    setMsg(null)
    call<AssistantBody>('').then((c) => { setCfg(c); setTimes(c.briefing_times.join(', ')); setPassword(''); setIcs('') }, (e: Error) => setMsg({ ok: false, text: e.message }))
  }, [open])

  if (!cfg) {
    return (
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader><DialogTitle>Assistant</DialogTitle><DialogDescription>Loading…</DialogDescription></DialogHeader>
          {msg && <p className="text-xs text-red-500">{msg.text}</p>}
        </DialogContent>
      </Dialog>
    )
  }

  const set = (p: Partial<AssistantBody>) => setCfg({ ...cfg, ...p })

  const save = async (extra: Record<string, unknown> = {}) => {
    setBusy('save')
    try {
      const c = await call<AssistantBody>('', {
        method: 'PUT',
        body: JSON.stringify({
          enabled: cfg.enabled, imap_user: cfg.imap_user, imap_host: cfg.imap_host, imap_port: Number(cfg.imap_port) || 993,
          imap_password: password, ics_url: ics,
          briefing_times: times.split(/[,\s]+/).filter(Boolean),
          reminder_minutes: Number(cfg.reminder_minutes) || 0, notes: cfg.notes, ...extra,
        }),
      })
      setCfg(c); setTimes(c.briefing_times.join(', ')); setPassword(''); setIcs('')
      setMsg({ ok: true, text: c.enabled ? 'Saved. The assistant is on.' : 'Saved.' })
      return true
    } catch (e) { setMsg({ ok: false, text: e instanceof Error ? e.message : String(e) }); return false } finally { setBusy('') }
  }

  const test = async () => {
    if (!(await save())) return
    setBusy('test')
    try {
      const r = await call<{ email: { ok: boolean; unread?: number; error?: string }; calendar: { ok: boolean; events_7d?: number; error?: string } }>('/test', { method: 'POST', body: '{}' })
      const e = r.email.ok ? `Email OK, ${r.email.unread} unread` : `Email: ${r.email.error}`
      const c = r.calendar.ok ? `Calendar OK, ${r.calendar.events_7d} events this week` : `Calendar: ${r.calendar.error}`
      setMsg({ ok: r.email.ok || r.calendar.ok, text: `${e} · ${c}` })
    } catch (err) { setMsg({ ok: false, text: err instanceof Error ? err.message : String(err) }) } finally { setBusy('') }
  }

  const brief = async () => {
    if (!(await save())) return
    setBusy('brief')
    try {
      const r = await call<{ session_id: string }>('/brief', { method: 'POST', body: '{}' })
      onOpenChange(false)
      void navigate({ to: '/$sessionId', params: { sessionId: r.session_id } })
    } catch (err) { setMsg({ ok: false, text: err instanceof Error ? err.message : String(err) }) } finally { setBusy('') }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] min-w-0 overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Assistant</DialogTitle>
          <DialogDescription>Reads your email and calendar and writes to you first: briefings, meeting heads-ups, reply drafts. It never sends email.</DialogDescription>
        </DialogHeader>

        <label className="flex items-center gap-2 text-sm">
          <input type="checkbox" checked={cfg.enabled} onChange={(e) => set({ enabled: e.target.checked })} />
          Assistant on (writes to you without being asked)
        </label>

        <div className="space-y-1">
          <div className={label}>Email address</div>
          <input className={input} value={cfg.imap_user} onChange={(e) => set({ imap_user: e.target.value })} placeholder="you@gmail.com" autoComplete="off" />
          <div className={label}>App password {cfg.has_password ? '(set — leave empty to keep)' : ''}</div>
          <input className={input} type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder={cfg.has_password ? '••••••••' : '16-letter app password'} autoComplete="new-password" />
          <p className={label}>Gmail: myaccount.google.com → Security → 2-Step Verification → App passwords. Outlook: account.microsoft.com → Security → App passwords.</p>
          <div className="flex gap-2">
            <div className="flex-1"><div className={label}>IMAP server (auto)</div><input className={input} value={cfg.imap_host} onChange={(e) => set({ imap_host: e.target.value })} placeholder="imap.gmail.com" /></div>
            <div className="w-20"><div className={label}>Port</div><input className={input} value={cfg.imap_port} onChange={(e) => set({ imap_port: Number(e.target.value) || 993 })} /></div>
          </div>
        </div>

        <div className="space-y-1">
          <div className={label}>Calendar private iCal link {cfg.has_calendar ? '(set — leave empty to keep)' : ''}</div>
          <input className={input} value={ics} onChange={(e) => setIcs(e.target.value)} placeholder={cfg.has_calendar ? 'https://… (saved)' : 'https://calendar.google.com/calendar/ical/…/basic.ics'} autoComplete="off" />
          <p className={label}>Google Calendar: Settings → your calendar → "Secret address in iCal format". Outlook: Settings → Calendar → Shared calendars → Publish → ICS.</p>
        </div>

        <div className="flex gap-2">
          <div className="flex-1"><div className={label}>Briefing times</div><input className={input} value={times} onChange={(e) => setTimes(e.target.value)} placeholder="07:30, 13:00, 18:30" /></div>
          <div className="w-32"><div className={label}>Remind before (min)</div><input className={input} value={cfg.reminder_minutes} onChange={(e) => set({ reminder_minutes: Number(e.target.value) || 0 })} /></div>
        </div>

        <div className="space-y-1">
          <div className={label}>Notes for the assistant</div>
          <textarea className={input} rows={3} dir="auto" value={cfg.notes} onChange={(e) => set({ notes: e.target.value })} placeholder="e.g. Important: mail from my supervisor. Ignore newsletters." />
        </div>

        {msg && <p className={msg.ok ? 'rounded-sm bg-green-500/10 px-3 py-2 text-xs text-green-600' : 'rounded-sm bg-red-500/10 px-3 py-2 text-xs text-red-500'}>{msg.text}</p>}

        <div className="flex flex-wrap justify-end gap-2">
          <Button type="button" variant="subtle" disabled={!!busy} onClick={() => { void test() }}>{busy === 'test' ? <Loader2 size={14} className="animate-spin" /> : null} Test</Button>
          <Button type="button" variant="subtle" disabled={!!busy} onClick={() => { void brief() }}>{busy === 'brief' ? <Loader2 size={14} className="animate-spin" /> : null} Brief me now</Button>
          <Button type="button" variant="primary" disabled={!!busy} onClick={() => { void save() }}>{busy === 'save' ? <Loader2 size={14} className="animate-spin" /> : null} Save</Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}

export function ForkAssistantDialogHost() {
  const [open, setOpen] = useState(false)
  useEffect(() => {
    const show = () => setOpen(true)
    window.addEventListener('fork-open-assistant', show)
    return () => window.removeEventListener('fork-open-assistant', show)
  }, [])
  return <ForkAssistantDialog open={open} onOpenChange={setOpen} />
}
