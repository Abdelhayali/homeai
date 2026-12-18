/**
 * Fork: the PC's models and launcher, reached the same way from the PC and the phone: HomeAI's own address
 * (`/llm/v1` = the launcher's router for every loaded model, `/launcher/api` = the launcher) with the Model API key.
 */
import { apiBaseUrl } from '@/api/base-url'
import { forkPolicyCall } from '@/components/settings/ForkPolicySection'

let key = ''

/** The PC's address: the API base without `/api` (the tunnel or fixed address on the phone, the local server on the PC). */
export function pcBase(): string {
  const b = apiBaseUrl().replace(/\/api\/?$/, '').replace(/\/+$/, '')
  return /^https?:\/\//.test(b) ? b : window.location.origin
}

export async function pcHeaders(): Promise<Record<string, string>> {
  if (!key) key = (await forkPolicyCall('GET')).online_key ?? ''
  return { 'Content-Type': 'application/json', ...(key ? { Authorization: `Bearer ${key}` } : {}) }
}

async function call<T>(path: string, body?: unknown): Promise<T> {
  const r = await fetch(`${pcBase()}${path}`, { method: body === undefined ? 'GET' : 'POST', headers: await pcHeaders(), body: body === undefined ? undefined : JSON.stringify(body) })
  if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`)
  return r.json() as Promise<T>
}

/** The loaded models' API ids (both launcher slots). */
export async function loadedModels(): Promise<string[]> {
  const j = await call<{ data?: { id: string }[] }>('/llm/v1/models')
  return (j.data ?? []).map((m) => m.id)
}

export type Slot = { slot: number; model: string | null; preset: string | null; health: string }
export type CatalogModel = { id: string; name: string; presets: { id: string; name: string; kernel?: string }[] }

export async function launcherStatus(): Promise<Slot[]> {
  return (await call<{ slots?: Slot[] }>('/launcher/api/status')).slots ?? []
}

export async function launcherCatalog(): Promise<CatalogModel[]> {
  return (await call<{ catalog: { models: CatalogModel[] } }>('/launcher/api/catalog')).catalog.models
}

export async function launcherStart(slot: number, id: string, preset: string, kernel?: string): Promise<void> {
  const r = await call<{ ok: boolean; error?: string }>('/launcher/api/start', { id, preset, kernel, params: [], slot })
  if (!r.ok) throw new Error(r.error || 'start failed')
}

export async function launcherStop(slot: number): Promise<void> {
  await call('/launcher/api/stop', { slot })
}

/** The last lines the model server printed (Model 1), newest last. */
export async function launcherLog(): Promise<string[]> {
  return (await call<{ log?: string[] }>('/launcher/api/status')).log ?? []
}
