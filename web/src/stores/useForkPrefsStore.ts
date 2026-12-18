/**
 * Fork: small switches of this app's own extras, kept on this device.
 */
import { create } from 'zustand'
import { createJSONStorage, persist } from 'zustand/middleware'

interface ForkPrefsState {
  /** A short sound when the agent finishes a turn. */
  doneSound: boolean
  setDoneSound: (on: boolean) => void
  /** The computer stays awake while an agent works (desktop app). */
  keepAwake: boolean
  setKeepAwake: (on: boolean) => void
  /** While a local model reads the chat, say how far it is. */
  readingProgress: boolean
  setReadingProgress: (on: boolean) => void
}

export const ON_OFF: readonly { value: 'on' | 'off'; label: string }[] = [
  { value: 'on', label: 'On' },
  { value: 'off', label: 'Off' },
]

export const useForkPrefsStore = create<ForkPrefsState>()(
  persist(
    (set) => ({
      doneSound: false,
      setDoneSound: (on) => set({ doneSound: on }),
      keepAwake: true,
      setKeepAwake: (on) => set({ keepAwake: on }),
      readingProgress: true,
      setReadingProgress: (on) => set({ readingProgress: on }),
    }),
    {
      name: 'homeai.extras',
      storage: createJSONStorage(() => localStorage),
      partialize: ({ doneSound, keepAwake, readingProgress }) => ({ doneSound, keepAwake, readingProgress }),
      merge: (persisted, current) => {
        const stored = (persisted ?? {}) as Record<string, unknown>
        const bool = (key: 'doneSound' | 'keepAwake' | 'readingProgress') => (typeof stored[key] === 'boolean' ? (stored[key] as boolean) : current[key])
        return { ...current, doneSound: bool('doneSound'), keepAwake: bool('keepAwake'), readingProgress: bool('readingProgress') }
      },
    },
  ),
)
