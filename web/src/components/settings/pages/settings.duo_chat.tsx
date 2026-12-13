/**
 * Settings -> Duo chat (fork): the user and two models in one conversation, on the PC and the phone. Model 1 answers,
 * Model 2 checks and fixes it, Model 1 replies and asks the next question, and so on; the user can step in any time.
 * Talks to the PC's model API (`/llm/v1`, the launcher's router: both loaded models) with the Model API key.
 */
import { useEffect, useRef, useState } from 'react'

import { apiBaseUrl } from '@/api/base-url'
import { forkPolicyCall } from '@/components/settings/ForkPolicySection'
import { SettingsPage } from '@/components/settings/SettingsPage'
import { Button } from '@/components/ui/button'

type Who = 'user' | 0 | 1
type Msg = { who: Who; text: string; speed?: string }

const NAMES = ['Model 1', 'Model 2']
const ROLE = [
  `You are Model 1 in a group chat with the user and Model 2 (another AI model). Messages from others are prefixed with their name.
When the user asks something, answer it well. When Model 2 corrects or improves your answer, accept the valid fixes honestly (say what you got wrong), point out anything Model 2 got wrong, and then ask ONE new, useful follow-up question that takes the topic further.
Keep each turn focused and reasonably short. Reply in the language the user uses. Do not prefix your reply with your own name.`,
  `You are Model 2 in a group chat with the user and Model 1 (another AI model). Messages from others are prefixed with their name.
Your job is to check the latest answer: find mistakes, missing points or unclear parts, and give the corrected or improved answer. If it is already right, say so briefly and add what is missing. When Model 1 asks a new question, answer it carefully.
Keep each turn focused and reasonably short. Reply in the language the user uses. Do not prefix your reply with your own name.`,
]

/** The PC's address: the API base without `/api` (the tunnel or fixed address on the phone, the local server on the PC). */
function pcBase(): string {
  const b = apiBaseUrl().replace(/\/api\/?$/, '').replace(/\/+$/, '')
  return /^https?:\/\//.test(b) ? b : window.location.origin
}

export function DuoChatSettingsPage() {
  const [models, setModels] = useState<string[]>([])
  const [seat, setSeat] = useState<[string, string]>(['', ''])
  const [turns, setTurns] = useState(4)
  const [think, setThink] = useState(false)
  const [msgs, setMsgs] = useState<Msg[]>([])
  const [input, setInput] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const key = useRef('')
  const history = useRef<Msg[]>([])
  const ctrl = useRef<AbortController | null>(null)
  const queue = useRef(0)
  const next = useRef<0 | 1>(0)
  const running = useRef(false)
  const end = useRef<HTMLDivElement>(null)

  const headers = () => ({ 'Content-Type': 'application/json', ...(key.current ? { Authorization: `Bearer ${key.current}` } : {}) })

  useEffect(() => {
    let stop = false
    const load = async () => {
      try {
        if (!key.current) key.current = (await forkPolicyCall('GET')).online_key ?? ''
        const r = await fetch(`${pcBase()}/llm/v1/models`, { headers: headers() })
        if (!r.ok) throw new Error(`model list: HTTP ${r.status}`)
        const ids: string[] = ((await r.json()).data ?? []).map((m: { id: string }) => m.id)
        if (stop) return
        setModels(ids)
        setSeat(([a, b]) => [ids.includes(a) ? a : ids[0] ?? '', ids.includes(b) ? b : ids[1] ?? ids[0] ?? ''])
        setError(ids.length ? null : 'No model is loaded on the PC. Load one in Settings → Model API → Two models.')
      } catch (e) {
        if (!stop) setError(`Cannot reach the PC's models: ${e instanceof Error ? e.message : String(e)}`)
      }
    }
    void load()
    const t = setInterval(load, 15000)
    return () => {
      stop = true
      clearInterval(t)
    }
  }, [])

  // Keep the newest message in view. Only the nearest scroller that scrolls up and down moves: scrollIntoView
  // would also slide the phone's settings sheet sideways (its list and page sit side by side) and leave it blank.
  useEffect(() => {
    if (!msgs.length) return
    let p = end.current?.parentElement ?? null
    while (p && !(p.scrollHeight > p.clientHeight && /(auto|scroll)/.test(getComputedStyle(p).overflowY))) p = p.parentElement
    if (p) p.scrollTop = p.scrollHeight
  }, [msgs])

  const show = () => setMsgs(history.current.map((m) => ({ ...m })))

  const messagesFor = (s: 0 | 1) => [
    { role: 'system', content: ROLE[s] },
    ...history.current.filter((h) => h.text).map((h) =>
      h.who === s ? { role: 'assistant', content: h.text } : { role: 'user', content: `[${h.who === 'user' ? 'User' : NAMES[h.who]}]: ${h.text}` },
    ),
  ]

  const speak = async (s: 0 | 1): Promise<boolean> => {
    const body = { model: seat[s], messages: messagesFor(s), stream: true, max_tokens: 2048, chat_template_kwargs: { enable_thinking: think } }
    const me: Msg = { who: s, text: '' }
    history.current.push(me)
    show()
    ctrl.current = new AbortController()
    let toks = 0
    let t1 = 0
    try {
      const r = await fetch(`${pcBase()}/llm/v1/chat/completions`, { method: 'POST', headers: headers(), body: JSON.stringify(body), signal: ctrl.current.signal })
      if (!r.ok || !r.body) throw new Error(`HTTP ${r.status}`)
      const rd = r.body.getReader()
      const dec = new TextDecoder()
      let buf = ''
      for (;;) {
        const { value, done } = await rd.read()
        if (done) break
        buf += dec.decode(value, { stream: true })
        let i
        while ((i = buf.indexOf('\n')) >= 0) {
          const line = buf.slice(0, i).trim()
          buf = buf.slice(i + 1)
          if (!line.startsWith('data:')) continue
          const data = line.slice(5).trim()
          if (data === '[DONE]') continue
          try {
            const d = JSON.parse(data).choices?.[0]?.delta ?? {}
            if (d.content) {
              if (!t1) t1 = performance.now()
              me.text += d.content
              toks++
              show()
            }
          } catch {
            /* a partial line */
          }
        }
      }
    } catch (e) {
      if (!(e instanceof DOMException && e.name === 'AbortError')) me.text += `\n[error: ${e instanceof Error ? e.message : String(e)}]`
    }
    ctrl.current = null
    me.text = me.text.replace(/^\s*\[?(Model [12])\]?:\s*/i, '').trim()
    if (t1 && toks > 1) me.speed = `${(toks / ((performance.now() - t1) / 1000)).toFixed(0)} tok/s`
    if (!me.text) history.current = history.current.filter((m) => m !== me)
    show()
    return !!me.text
  }

  const run = async () => {
    if (running.current) return
    running.current = true
    setBusy(true)
    while (queue.current > 0) {
      const ok = await speak(next.current)
      if (!ok) {
        queue.current = 0
        break
      }
      queue.current--
      next.current = next.current === 0 ? 1 : 0
    }
    running.current = false
    setBusy(false)
  }

  const stopNow = async () => {
    queue.current = 0
    ctrl.current?.abort()
    while (running.current) await new Promise((r) => setTimeout(r, 50))
  }

  const send = async () => {
    const t = input.trim()
    if (!t) return
    setInput('')
    await stopNow() // stepping in: the model speaking stops, its words so far stay
    history.current.push({ who: 'user', text: t })
    show()
    next.current = 0
    queue.current = Math.max(1, turns)
    void run()
  }

  const select = 'min-w-0 flex-1 rounded-md border border-(--color-border) bg-(--bg-card) px-2 py-1 text-sm'
  const color = (w: Who) => (w === 'user' ? '#3d8a5a' : w === 0 ? '#4b88b5' : '#b5734b')

  return (
    <SettingsPage title="Duo chat" description="You and two models in one chat: Model 1 answers, Model 2 checks and fixes it, then the next question. Type any time to step in.">
      <div className="flex flex-col gap-2 text-sm">
        {[0, 1].map((s) => (
          <label key={s} className="flex items-center gap-2">
            <span className="w-16 shrink-0 font-semibold" style={{ color: color(s as 0 | 1) }}>{NAMES[s]}</span>
            <select className={select} value={seat[s]} onChange={(e) => setSeat(s === 0 ? [e.target.value, seat[1]] : [seat[0], e.target.value])}>
              {models.length ? models.map((m) => <option key={m} value={m}>{m}</option>) : <option value="">no model loaded</option>}
            </select>
          </label>
        ))}
        <div className="flex flex-wrap items-center gap-4">
          <label className="flex items-center gap-2">
            Turns after you
            <input type="number" min={1} max={20} value={turns} onChange={(e) => setTurns(Math.max(1, Math.min(20, +e.target.value || 4)))} className="w-14 rounded-md border border-(--color-border) bg-(--bg-card) px-2 py-1" />
          </label>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={think} onChange={(e) => setThink(e.target.checked)} /> Think
          </label>
          <Button type="button" size="xs" variant="subtle" onClick={() => void stopNow().then(() => { history.current = []; show() })}>New chat</Button>
        </div>
        {models.length === 1 ? <p className="text-(--color-text-muted)">Only one model is loaded: both seats use it. Load a second model in Settings → Model API → Two models (Model 2) for a real second opinion.</p> : null}
        {error ? <p role="alert" className="text-(--accent-orange-text)">{error}</p> : null}
      </div>

      <div className="mt-3 flex flex-col gap-2">
        {msgs.map((m, i) => (
          <div key={i} dir="auto" className="rounded-lg border border-(--color-border) bg-(--bg-card) px-3 py-2" style={{ borderInlineStartWidth: 4, borderInlineStartColor: color(m.who) }}>
            <div className="text-xs font-semibold" style={{ color: color(m.who) }}>
              {m.who === 'user' ? 'You' : NAMES[m.who]} {m.speed ? <span className="font-normal text-(--color-text-muted)">{m.speed}</span> : null}
            </div>
            <div dir="auto" className="whitespace-pre-wrap text-sm" style={{ unicodeBidi: 'plaintext' }}>{m.text || '…'}</div>
          </div>
        ))}
        <div ref={end} />
      </div>

      <div className="sticky bottom-0 mt-3 flex gap-2 bg-(--color-bg) py-2">
        <textarea
          dir="auto"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              void send()
            }
          }}
          placeholder="Ask a question, or step in any time…"
          className="h-16 min-w-0 flex-1 resize-none rounded-lg border border-(--color-border) bg-(--bg-card) p-2 text-sm"
        />
        <div className="flex flex-col gap-1">
          <Button type="button" size="xs" variant="primary" onClick={() => void send()}>Send</Button>
          <Button type="button" size="xs" variant="subtle" disabled={!busy} onClick={() => void stopNow()}>Stop</Button>
          <Button type="button" size="xs" variant="subtle" disabled={busy || !msgs.length} onClick={() => { queue.current = Math.max(1, turns); void run() }}>Continue</Button>
        </div>
      </div>
    </SettingsPage>
  )
}
