/**
 * Fork: the `send_file` tool's card. The agent handed the user a file: a
 * picture shows inline; every file gets Open and Download (on the phone the
 * share sheet, so it can be saved or sent on).
 */
import { useState } from 'react'
import { Download, ExternalLink, FileText, Loader2 } from 'lucide-react'

import { apiAuthHeaders } from '@/api/auth'
import { workspaceMediaUrl } from '@/api/client/agent'
import { isMobileApp } from '@/lib/mobile-app'
import { tauriDownload } from '@/lib/tauri-download'
import { useAgentStore } from '@/stores/useAgentStore'
import { GenericResult } from './GenericResult'

interface Card { path: string; name: string; size: number; note?: string | null }

export function parseSentFile(result: string): Card | null {
  const first = result.split('\n', 1)[0]
  if (!first.startsWith('SENT_FILE ')) return null
  try {
    const v = JSON.parse(first.slice('SENT_FILE '.length)) as Card
    return v && typeof v.path === 'string' ? v : null
  } catch {
    return null
  }
}

const IMAGE = /\.(png|jpe?g|gif|webp|bmp|svg)$/i

function size(n: number) {
  if (n < 1024) return `${n} B`
  if (n < 1024 ** 2) return `${(n / 1024).toFixed(0)} KB`
  return `${(n / 1024 ** 2).toFixed(1)} MB`
}

export function SendFileResult({ result }: { result: string }) {
  const card = parseSentFile(result)
  const sessionId = useAgentStore((s) => s.sessionId)
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null)
  if (!card || !sessionId) return <GenericResult result={result} />
  const view = workspaceMediaUrl(sessionId, card.path)
  const dl = workspaceMediaUrl(sessionId, card.path, { download: true })
  const download = async () => {
    setBusy(true)
    setStatus(null)
    // Android: the app downloads it natively into Downloads and opens it.
    if (isMobileApp()) {
      try {
        const { invoke } = await import('@tauri-apps/api/core')
        const url = new URL(dl, window.location.href).toString()
        const savedTo = await invoke<string>('fork_download', {
          url, filename: card.name, authorization: apiAuthHeaders(url).Authorization ?? null, origin: window.location.origin,
        })
        setStatus({ ok: true, text: `Saved to ${savedTo}` })
      } catch (e) {
        setStatus({ ok: false, text: e instanceof Error ? e.message : String(e) })
      } finally {
        setBusy(false)
      }
      return
    }
    try {
      const res = await fetch(dl, { headers: apiAuthHeaders(dl) })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const blobUrl = URL.createObjectURL(await res.blob())
      await tauriDownload(blobUrl, card.name)
      window.setTimeout(() => URL.revokeObjectURL(blobUrl), 60_000)
    } catch {
      await tauriDownload(dl, card.name)
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className="flex flex-col gap-2 rounded-sm border border-(--color-border) bg-(--bg-card) p-2" data-fork-sent-file="">
      {IMAGE.test(card.name) && <img src={view} alt={card.name} className="max-h-72 w-auto self-start rounded-sm object-contain" loading="lazy" />}
      <div className="flex items-center gap-2">
        <FileText size={16} className="shrink-0 text-(--color-text-muted)" aria-hidden="true" />
        <div className="min-w-0 flex-1">
          <div className="truncate text-sm font-medium">{card.name}</div>
          <div className="truncate text-meta text-(--color-text-muted)">{size(card.size)}{card.note ? ` · ${card.note}` : ''}</div>
        </div>
        <a href={view} target="_blank" rel="noreferrer" className="rounded p-1.5 text-(--color-text-muted) hover:text-(--color-text)" aria-label="Open">
          <ExternalLink size={16} />
        </a>
        <button type="button" onClick={() => { void download() }} className="flex items-center gap-1 rounded bg-(--bg-key) px-2 py-1 text-xs" aria-label="Download">
          {busy ? <Loader2 size={14} className="animate-spin" /> : <Download size={14} />} Download
        </button>
      </div>
      {status && <div className={status.ok ? 'text-meta text-green-600' : 'text-meta text-red-500'}>{status.text}</div>}
    </div>
  )
}
