/**
 * Fork: Settings → General, this app's own extras.
 * - While the agent works: keep the computer awake, a sound when it is done,
 *   and the "Reading the chat" progress line of a local model.
 * - Chat backups: where the copies of the chat database are, the newest one,
 *   and "Back up now". The server makes one copy a day by itself.
 */
import { useCallback, useEffect, useState } from 'react'
import { apiBaseUrl } from '@/api/base-url'
import { playDoneSound } from '@/components/ForkRunEffects'
import { Button } from '@/components/ui/button'
import { PanelRow } from '@/components/ui/panel-row'
import { PanelSection } from '@/components/ui/panel-section'
import { SegmentedControl } from '@/components/ui/segmented-control'
import { ON_OFF, useForkPrefsStore } from '@/stores/useForkPrefsStore'

function OnOff({ label, value, onChange }: { label: string; value: boolean; onChange: (on: boolean) => void }) {
  return (
    <SegmentedControl
      label={label}
      value={value ? 'on' : 'off'}
      onChange={(next) => onChange(next === 'on')}
      options={ON_OFF.map((o) => ({ value: o.value, label: o.label }))}
    />
  )
}

interface BackupStatus {
  folder: string
  count: number
  keeps: number
  newest: { name: string; at: string; bytes: number } | null
}

async function backupCall(method: 'GET' | 'POST'): Promise<BackupStatus> {
  const res = await fetch(`${apiBaseUrl()}/fork/backup`, { method })
  if (!res.ok) {
    const detail = await res.json().then((j: { detail?: string }) => j.detail, () => undefined)
    throw new Error(detail || `HTTP ${res.status}`)
  }
  return res.json() as Promise<BackupStatus>
}

function megabytes(bytes: number): string {
  return `${(bytes / 1_048_576).toFixed(bytes < 10_485_760 ? 1 : 0)} MB`
}

function BackupRows() {
  const [status, setStatus] = useState<BackupStatus | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    let gone = false
    backupCall('GET').then((s) => { if (!gone) setStatus(s) }, () => {})
    return () => { gone = true }
  }, [])

  const backUp = useCallback(() => {
    setBusy(true)
    setError('')
    backupCall('POST').then(
      (s) => { setStatus(s); setBusy(false) },
      (e: unknown) => { setError(e instanceof Error ? e.message : String(e)); setBusy(false) },
    )
  }, [])

  const newest = status?.newest
  return (
    <PanelSection title="Chat backups" flush>
      <PanelRow
        label="Back up chats"
        description={
          error
            ? `Couldn't make the copy: ${error}`
            : newest
              ? `Newest copy: ${newest.at}, ${megabytes(newest.bytes)}. One copy is made every day and the newest ${status?.keeps ?? 7} are kept.`
              : 'No copy yet. One copy is made every day by itself.'
        }
      >
        <Button variant="subtle" size="sm" onClick={backUp} disabled={busy}>
          {busy ? 'Copying…' : 'Back up now'}
        </Button>
      </PanelRow>
      {status && (
        <PanelRow label="Folder" description="To go back to a copy: quit HomeAI and put the copy in place of the chat database.">
          <code className="block max-w-[18rem] truncate text-xs" title={status.folder}>{status.folder}</code>
        </PanelRow>
      )}
    </PanelSection>
  )
}

export function ForkExtrasSection() {
  const keepAwake = useForkPrefsStore((s) => s.keepAwake)
  const setKeepAwake = useForkPrefsStore((s) => s.setKeepAwake)
  const doneSound = useForkPrefsStore((s) => s.doneSound)
  const setDoneSound = useForkPrefsStore((s) => s.setDoneSound)
  const readingProgress = useForkPrefsStore((s) => s.readingProgress)
  const setReadingProgress = useForkPrefsStore((s) => s.setReadingProgress)
  return (
    <>
      <PanelSection title="While the agent works" flush>
        <PanelRow label="Keep the computer awake" description="The PC does not go to sleep while an agent works. The screen may still turn off. Desktop app only.">
          <OnOff label="Keep the computer awake" value={keepAwake} onChange={setKeepAwake} />
        </PanelRow>
        <PanelRow label="Sound when done" description="A short sound when the agent finishes in the open chat.">
          <OnOff label="Sound when done" value={doneSound} onChange={(on) => { setDoneSound(on); if (on) playDoneSound() }} />
        </PanelRow>
        <PanelRow label="Reading progress" description="While a model on this PC reads a long chat, a line says how far it is and how long is left.">
          <OnOff label="Reading progress" value={readingProgress} onChange={setReadingProgress} />
        </PanelRow>
      </PanelSection>
      <BackupRows />
    </>
  )
}
