/**
 * Fork: temporary chats. The new-chat draft can be switched to "Temporary";
 * its first message then carries ``temporary=true`` and the server starts a
 * session that never updates the long-term memory and stays out of the
 * session lists. Leaving it (another chat, a new chat) deletes it; the server
 * also deletes leftovers at start and after 30 idle minutes.
 */
import { create } from 'zustand'

const STORAGE_KEY = 'rafiq.temporarySessions'

function loadIds(): string[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    const parsed: unknown = raw ? JSON.parse(raw) : []
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === 'string') : []
  } catch {
    return []
  }
}

function saveIds(ids: string[]) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(ids))
  } catch {
    /* private mode: the server still cleans up */
  }
}

const bare = (id: string) => id.replace(/-/g, '').toLowerCase()

interface TemporaryChatState {
  /** The new-chat draft will start a temporary chat. */
  draft: boolean
  /** Temporary sessions this device started and has not deleted yet. */
  ids: string[]
  setDraft: (on: boolean) => void
  add: (id: string) => void
  remove: (id: string) => void
}

export const useTemporaryChat = create<TemporaryChatState>((set, get) => ({
  draft: false,
  ids: loadIds(),
  setDraft: (on) => set({ draft: on }),
  add: (id) => {
    if (get().ids.some((x) => bare(x) === bare(id))) return
    const ids = [...get().ids, id]
    saveIds(ids)
    set({ ids })
  },
  remove: (id) => {
    const ids = get().ids.filter((x) => bare(x) !== bare(id))
    saveIds(ids)
    set({ ids })
  },
}))

export function isTemporarySession(id: string | null | undefined): boolean {
  if (!id) return false
  return useTemporaryChat.getState().ids.some((x) => bare(x) === bare(id))
}

/** Whether the next ``POST /agent/chat`` without a session starts a temporary chat. */
export function takeDraftTemporary(): boolean {
  return useTemporaryChat.getState().draft
}

/** The first message of a temporary draft was accepted as ``sessionId``. */
export function adoptTemporarySession(sessionId: string) {
  const st = useTemporaryChat.getState()
  st.add(sessionId)
  st.setDraft(false)
}

/** Drops a saved "reopen here" route that points at a deleted temporary chat. */
function dropSavedRoutes(id: string) {
  try {
    for (let i = localStorage.length - 1; i >= 0; i--) {
      const key = localStorage.key(i)
      if (!key || !key.startsWith('oa-last-route')) continue
      const value = localStorage.getItem(key) ?? ''
      if (bare(value).includes(bare(id))) localStorage.removeItem(key)
    }
  } catch {
    /* no storage */
  }
}

// Passed in by `installTemporaryChatCleanup`: the API client imports this module.
let deleteOnServer: (id: string) => Promise<unknown> = async () => {}

function forget(id: string) {
  useTemporaryChat.getState().remove(id)
  dropSavedRoutes(id)
  void deleteOnServer(id).catch(() => {
    /* gone already, or the server is away: its own sweep deletes it */
  })
}

/** The part of the agent store this needs (passed in to keep imports one-way). */
interface SessionStore {
  getState: () => { sessionId: string | null }
  subscribe: (listener: (state: { sessionId: string | null }, prev: { sessionId: string | null }) => void) => () => void
}

let installed = false

/**
 * Deletes a temporary chat as soon as the user leaves it, and any this device
 * left behind (the app was closed while one was open).
 */
export function installTemporaryChatCleanup(store: SessionStore, deleteSession: (id: string) => Promise<unknown>) {
  if (installed) return
  installed = true
  deleteOnServer = deleteSession
  const current = store.getState().sessionId
  for (const id of useTemporaryChat.getState().ids) {
    if (!current || bare(current) !== bare(id)) forget(id)
  }
  store.subscribe((state, prev) => {
    const left = prev.sessionId
    if (left && left !== state.sessionId && isTemporarySession(left)) forget(left)
    // A new-chat draft starts as a normal chat each time.
    if (left !== state.sessionId && state.sessionId === null && prev.sessionId !== null) {
      useTemporaryChat.getState().setDraft(false)
    }
  })
}
