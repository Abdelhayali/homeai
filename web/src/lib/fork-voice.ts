/**
 * Fork: voice. Replies read aloud when they finish (speechSynthesis), and
 * questions spoken instead of typed, in Arabic or English.
 *
 * Speech input:
 * - Android app: the system voice dialog (`fork_listen`, Google's recognizer).
 * - Elsewhere: the browser's SpeechRecognition when it has one; otherwise the
 *   microphone is recorded and sent to the server's `/api/fork/transcribe`.
 */
import { apiBaseUrl } from '@/api/base-url'
import { getPlatform } from '@/hooks/use-platform'
import { isMobileApp } from '@/lib/mobile-app'
import { useToastStore } from '@/stores/useToastStore'

const isTauri = () => getPlatform().isTauri
const isTauriMobile = () => isMobileApp()

export type VoiceLang = 'auto' | 'ar' | 'en'

const KEY_READ = 'fork.voice.read'
const KEY_LANG = 'fork.voice.lang'

export function voiceSettings(): { read: boolean; lang: VoiceLang } {
  const lang = (localStorage.getItem(KEY_LANG) as VoiceLang | null) ?? 'auto'
  return { read: localStorage.getItem(KEY_READ) === '1', lang: ['auto', 'ar', 'en'].includes(lang) ? lang : 'auto' }
}

export function setVoiceSettings(next: Partial<{ read: boolean; lang: VoiceLang }>) {
  if (next.read !== undefined) {
    localStorage.setItem(KEY_READ, next.read ? '1' : '0')
    if (!next.read) stopSpeaking()
  }
  if (next.lang) localStorage.setItem(KEY_LANG, next.lang)
  window.dispatchEvent(new Event('fork-voice-settings'))
}

const ARABIC = /[؀-ۿ]/g

/** "ar" when most letters are Arabic, else "en". */
export function detectLang(text: string): 'ar' | 'en' {
  const ar = (text.match(ARABIC) ?? []).length
  const latin = (text.match(/[A-Za-z]/g) ?? []).length
  return ar > latin * 0.5 ? 'ar' : 'en'
}

/** Markdown to something worth hearing: no code blocks, links, tables or symbols. */
export function speakableText(md: string): string {
  return md
    .replace(/```[\s\S]*?```/g, ' (code) ')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/^\s*\|.*\|\s*$/gm, '')
    .replace(/^#{1,6}\s+/gm, '')
    .replace(/[*_~>#|]/g, '')
    .replace(/https?:\/\/\S+/g, '')
    .replace(/\n{2,}/g, '. ')
    .replace(/\s+/g, ' ')
    .trim()
}

function pickVoice(lang: 'ar' | 'en'): SpeechSynthesisVoice | undefined {
  const voices = window.speechSynthesis?.getVoices() ?? []
  return voices.find((v) => v.lang.toLowerCase().startsWith(lang) && /natural|online|neural/i.test(v.name))
    ?? voices.find((v) => v.lang.toLowerCase().startsWith(lang))
}

// Android: the WebView has no speechSynthesis, so the app speaks with the
// phone engine (`fork_speak`), one chunk after another.
let nativeRun = 0
let nativeSpeaking = false

async function nativeInvoke(cmd: string, args?: Record<string, unknown>): Promise<void> {
  const { invoke } = await import('@tauri-apps/api/core')
  await invoke(cmd, args)
}

export function stopSpeaking() {
  if (isTauriMobile()) {
    nativeRun += 1
    nativeSpeaking = false
    void nativeInvoke('fork_stop_speaking').catch(() => {})
    return
  }
  window.speechSynthesis?.cancel()
}

export function isSpeaking(): boolean {
  if (isTauriMobile()) return nativeSpeaking
  return Boolean(window.speechSynthesis?.speaking || window.speechSynthesis?.pending)
}

/** Read `markdown` aloud; long text is split so engines don't cut it off. */
export function speak(markdown: string, langSetting: VoiceLang = voiceSettings().lang, onEnd?: () => void) {
  const text = speakableText(markdown)
  if (!text) { onEnd?.(); return }
  const chunks = text.match(/[^.!?؟\n]{1,220}[.!?؟]?/g) ?? [text]
  if (isTauriMobile()) {
    const run = ++nativeRun
    nativeSpeaking = true
    void (async () => {
      try {
        for (const [i, chunk] of chunks.entries()) {
          if (run !== nativeRun) return
          const lang = langSetting === 'auto' ? detectLang(chunk) : langSetting
          await nativeInvoke('fork_speak', { text: chunk.trim(), lang: lang === 'ar' ? 'ar-EG' : 'en-US', flush: i === 0 })
        }
      } catch (e) {
        console.error('[fork-voice] speak failed:', e)
        useToastStore.getState().push({ tone: 'error', title: "Couldn't read aloud", description: e instanceof Error ? e.message : String(e) })
      } finally {
        if (run === nativeRun) { nativeSpeaking = false; onEnd?.() }
      }
    })()
    return
  }
  const synth = window.speechSynthesis
  if (!synth) { onEnd?.(); return }
  synth.cancel()
  chunks.forEach((chunk, i) => {
    const lang = langSetting === 'auto' ? detectLang(chunk) : langSetting
    const u = new SpeechSynthesisUtterance(chunk.trim())
    u.lang = lang === 'ar' ? 'ar-EG' : 'en-US'
    const v = pickVoice(lang)
    if (v) u.voice = v
    if (i === chunks.length - 1 && onEnd) { u.onend = onEnd; u.onerror = onEnd }
    synth.speak(u)
  })
}

function bcp47(lang: VoiceLang): string | undefined {
  if (lang === 'ar') return 'ar-EG'
  if (lang === 'en') return 'en-US'
  return navigator.language || undefined
}

type Recognition = {
  lang: string
  interimResults: boolean
  maxAlternatives: number
  onresult: ((e: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null
  onerror: ((e: { error: string }) => void) | null
  onend: (() => void) | null
  start: () => void
  stop: () => void
}

function browserRecognition(): (new () => Recognition) | null {
  const w = window as unknown as { SpeechRecognition?: new () => Recognition; webkitSpeechRecognition?: new () => Recognition }
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null
}

let activeRecorder: { stop: () => void } | null = null

/** True while the desktop is recording (tap the mic again to stop). */
export function isRecording(): boolean {
  return activeRecorder !== null
}

export function stopRecording() {
  activeRecorder?.stop()
}

/**
 * Listen once and return the text. On the desktop without browser speech
 * recognition this records until `stopRecording()` (or 60 s), then
 * transcribes on the server.
 */
export async function listen(lang: VoiceLang = voiceSettings().lang, transcribe?: (audio: Blob, lang: VoiceLang) => Promise<string>): Promise<string> {
  if (isTauri() && isTauriMobile()) {
    const { invoke } = await import('@tauri-apps/api/core')
    return invoke<string>('fork_listen', { lang: lang === 'auto' ? null : bcp47(lang) })
  }
  const Rec = browserRecognition()
  if (Rec && !isTauri()) {
    return new Promise((resolve, reject) => {
      const r = new Rec()
      r.lang = bcp47(lang) ?? 'en-US'
      r.interimResults = false
      r.maxAlternatives = 1
      let text = ''
      r.onresult = (e) => { text = Array.from(e.results).map((x) => x[0]?.transcript ?? '').join(' ') }
      r.onerror = (e) => reject(new Error(e.error))
      r.onend = () => (text.trim() ? resolve(text.trim()) : reject(new Error('No speech heard')))
      r.start()
    })
  }
  if (!transcribe) throw new Error('Voice input is not available here')
  const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
  const rec = new MediaRecorder(stream)
  const parts: Blob[] = []
  rec.ondataavailable = (e) => { if (e.data.size) parts.push(e.data) }
  const done = new Promise<Blob>((resolve) => {
    rec.onstop = () => {
      stream.getTracks().forEach((t) => t.stop())
      activeRecorder = null
      resolve(new Blob(parts, { type: rec.mimeType || 'audio/webm' }))
    }
  })
  const timer = window.setTimeout(() => rec.state !== 'inactive' && rec.stop(), 60_000)
  activeRecorder = { stop: () => { window.clearTimeout(timer); if (rec.state !== 'inactive') rec.stop() } }
  window.dispatchEvent(new Event('fork-voice-settings'))
  rec.start()
  const audio = await done
  window.dispatchEvent(new Event('fork-voice-settings'))
  return transcribe(audio, lang)
}

/** Desktop fallback: the server transcribes the recording (`/api/fork/transcribe`). */
export async function serverTranscribe(audio: Blob, lang: VoiceLang): Promise<string> {
  const form = new FormData()
  form.append('audio', audio, 'speech.webm')
  form.append('lang', lang)
  const res = await fetch(`${apiBaseUrl()}/fork/transcribe`, { method: 'POST', body: form })
  const body = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error((body as { detail?: string }).detail ?? `Transcription failed (${res.status})`)
  return String((body as { text?: string }).text ?? '').trim()
}
