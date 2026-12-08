/**
 * Fork: "Memory". What the assistant knows about the user (`user.md`, filled
 * in after every reply), the user's standing preferences, and the other
 * pages it keeps (projects, notes). Editable; saved to the server's memory.
 */
import { useEffect, useState } from 'react'
import { Loader2 } from 'lucide-react'

import { apiBaseUrl } from '@/api/base-url'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'

interface MemoryBody { user: string; preferences: string; pages: Array<{ path?: string; title?: string } | string>; page?: { path: string; content: string } }

async function getMemory(page?: string): Promise<MemoryBody> {
  const res = await fetch(`${apiBaseUrl()}/fork/memory${page ? `?page=${encodeURIComponent(page)}` : ''}`)
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return res.json()
}

async function putMemory(page: string, content: string) {
  const res = await fetch(`${apiBaseUrl()}/fork/memory`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ page, content }) })
  if (!res.ok) throw new Error(((await res.json().catch(() => ({}))) as { detail?: string }).detail ?? `HTTP ${res.status}`)
}

const pagePath = (p: MemoryBody['pages'][number]) => (typeof p === 'string' ? p : p.path ?? '')

export function ForkMemoryDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const [tab, setTab] = useState('user.md')
  const [pages, setPages] = useState<string[]>([])
  const [text, setText] = useState('')
  const [saved, setSaved] = useState('')
  const [state, setState] = useState<'loading' | 'idle' | 'saving'>('loading')
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setState('loading')
    getMemory(tab === 'user.md' || tab === 'preferences.md' ? undefined : tab).then((m) => {
      const others = m.pages.map(pagePath).filter((p) => p && p !== 'user.md' && p !== 'preferences.md')
      setPages(others)
      const t = tab === 'user.md' ? m.user : tab === 'preferences.md' ? m.preferences : m.page?.content ?? ''
      setText(t)
      setSaved(t)
      setError(null)
      setState('idle')
    }, (e: Error) => { setError(e.message); setState('idle') })
  }, [open, tab])

  const save = async () => {
    setState('saving')
    try { await putMemory(tab, text); setSaved(text); setError(null) } catch (e) { setError(e instanceof Error ? e.message : String(e)) } finally { setState('idle') }
  }
  const label = (p: string) => (p === 'user.md' ? 'About me' : p === 'preferences.md' ? 'Preferences' : p.replace(/\.md$/, ''))

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] min-w-0 overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Memory</DialogTitle>
          <DialogDescription>What the assistant knows. It adds to this after every reply; you can edit it.</DialogDescription>
        </DialogHeader>
        <div className="flex flex-wrap gap-1" role="tablist">
          {['user.md', 'preferences.md', ...pages].map((p) => (
            <button key={p} type="button" role="tab" aria-selected={tab === p} onClick={() => setTab(p)}
              className={tab === p ? 'rounded bg-(--bg-key) px-2 py-1 text-xs' : 'rounded px-2 py-1 text-xs text-(--color-text-muted) hover:text-(--color-text)'}>
              {label(p)}
            </button>
          ))}
        </div>
        {error && <p className="rounded-sm bg-red-500/10 px-3 py-2 text-xs text-red-500">{error}</p>}
        {state === 'loading' ? (
          <p className="text-xs text-(--color-text-muted)"><Loader2 size={12} className="inline animate-spin" /> Loading…</p>
        ) : (
          <textarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            dir="auto"
            rows={14}
            className="w-full rounded-sm border border-(--color-border) bg-(--bg-page) p-2 font-mono text-xs"
            placeholder="Nothing yet. Chat a little, or write facts here (one per line)."
          />
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="primary" disabled={state !== 'idle' || text === saved} onClick={() => { void save() }}>
            {state === 'saving' ? <Loader2 size={14} className="animate-spin" /> : null} Save
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}

export function ForkMemoryDialogHost() {
  const [open, setOpen] = useState(false)
  useEffect(() => {
    const show = () => setOpen(true)
    window.addEventListener('fork-open-memory', show)
    return () => window.removeEventListener('fork-open-memory', show)
  }, [])
  return <ForkMemoryDialog open={open} onOpenChange={setOpen} />
}
