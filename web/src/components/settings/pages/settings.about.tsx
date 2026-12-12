/**
 * Settings → About OpenAgentd — app identity, this app's version, app
 * updates (desktop and mobile shells), and community links. The server's
 * version and its update sit on its row in Settings → Devices.
 */
import { useEffect, useState } from 'react'
import { AlertTriangle } from 'lucide-react'


import { SettingsPage } from '@/components/settings/SettingsPage'
import { PanelRow } from '@/components/ui/panel-row'
import { PanelSection } from '@/components/ui/panel-section'
import { TEXT } from '@/components/settings/tokens'
import { SectionCard } from '@/components/ui/section-card'
import { getPlatform } from '@/hooks/use-platform'
import { clientLabel, clientVersion, versionSkew, WEB_BUILD_VERSION } from '@/lib/app-version'
import { hasInAppUpdates, updatesByPackage } from '@/lib/updater'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { useHealthQuery } from '@/queries/useHealthQuery'

// ── Identity ──────────────────────────────────────────────────────────────

const TAGLINE = 'Your assistant on your own computer'

function IdentityCard({ version }: { version?: string }) {
  return (
    <SectionCard>
      <div className="flex items-center gap-4 px-4 py-5 sm:px-5">
        <span aria-hidden="true" className="relative flex size-14 shrink-0 items-center justify-center rounded-full bg-[#1a1714] text-2xl font-bold text-[#faf6ec]">
          R<span className="absolute right-2.5 bottom-3 size-2 rounded-full bg-[#4b88b5]" />
        </span>
        <div className="min-w-0 flex-1">
          <span className="block text-lg font-semibold text-(--color-text)">Rafiq</span>
          <p className={cn('mt-0.5 font-mono', TEXT.hint)}>
            {version ? `${TAGLINE} · v${version}` : TAGLINE}
          </p>
        </div>
      </div>
    </SectionCard>
  )
}

// ── Version ───────────────────────────────────────────────────────────────

function useClientVersion(): string | undefined {
  const [version, setVersion] = useState<string | undefined>(WEB_BUILD_VERSION)
  useEffect(() => {
    let cancelled = false
    void clientVersion().then((v) => { if (!cancelled && v) setVersion(v) })
    return () => { cancelled = true }
  }, [])
  return version
}

/** What an app older than its server does about it, where this app gets its updates. */
function appUpdateAdvice(): string {
  const { isTauri, os } = getPlatform()
  if (isTauri && os === 'ios') return 'Update it from TestFlight or the App Store'
  if (updatesByPackage()) return 'Install the newer .deb'
  return 'Update the app'
}

function skewMessage(client: string, server: string): { warn: boolean; text: string } | null {
  const skew = versionSkew(client, server)
  if (skew.kind === 'major-minor') {
    return {
      warn: true,
      text: skew.newer === 'client'
        ? 'The server is older than this app. Update the server to use every feature.'
        : `This app is older than the server. ${appUpdateAdvice()} to use every feature.`,
    }
  }
  if (skew.kind === 'patch') {
    return {
      warn: false,
      text: `Patch versions differ (the ${skew.newer} is newer); they work together.`,
    }
  }
  return null
}

/**
 * This app's version, and a word when it and its server are far enough
 * apart to matter. The server's own version is on its row in Computers.
 */
function VersionSection({ client, server }: { client?: string; server?: string }) {
  const skew = client && server ? skewMessage(client, server) : null

  return (
    <PanelSection title="Version" flush>
      <PanelRow label={clientLabel()} description="The app on this device.">
        <span className="font-mono text-sm text-(--color-text)">{client ? `v${client}` : 'unknown'}</span>
      </PanelRow>
      {skew ? (
        <p
          role={skew.warn ? 'alert' : 'status'}
          className={cn(
            'flex items-start gap-2 px-4 py-3 sm:px-5',
            TEXT.hint,
            skew.warn && 'text-(--accent-orange-text)',
          )}
        >
          {skew.warn && <AlertTriangle size={14} className="mt-0.5 shrink-0" aria-hidden="true" />}
          <span>{skew.text}</span>
        </p>
      ) : null}
    </PanelSection>
  )
}

// ── Updates ───────────────────────────────────────────────────────────────

/** Windows and Android: ask the update notice to check now; it reports "up to date" or offers the new version. */
function UpdatesSection() {
  const [busy, setBusy] = useState(false)
  if (!hasInAppUpdates()) return null
  const check = async () => {
    setBusy(true)
    try {
      const { emit } = await import('@tauri-apps/api/event')
      await emit('updater-check-requested')
    } finally {
      setTimeout(() => setBusy(false), 3000)
    }
  }
  return (
    <PanelSection title="Updates" flush>
      <PanelRow label="New version" description="Looks for a newer Rafiq on GitHub. Rafiq also checks by itself every few hours.">
        <Button type="button" variant="primary" size="xs" disabled={busy} onClick={() => void check()}>
          {busy ? 'Checking…' : 'Check for updates'}
        </Button>
      </PanelRow>
    </PanelSection>
  )
}

// ── Page ──────────────────────────────────────────────────────────────────

export function AboutSettingsPage() {
  const serverVersion = useHealthQuery().data?.version
  const client = useClientVersion()

  return (
    <SettingsPage title="About Rafiq">
      <IdentityCard version={client ?? serverVersion} />

      <VersionSection client={client} server={serverVersion} />

      <UpdatesSection />

    </SettingsPage>
  )
}
