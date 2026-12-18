/**
 * Fork: three commands on the open chat: save it as a Markdown file, copy it
 * whole, and show its numbers (messages, tokens, cache use, speed).
 */
import type { ContentBlock } from '@/api/types'
import { copyText } from '@/lib/copy-text'
import { tauriDownload } from '@/lib/tauri-download'
import { useAgentStore } from '@/stores/useAgentStore'
import { useToastStore } from '@/stores/useToastStore'

type Block = Pick<ContentBlock, 'type' | 'content' | 'toolName' | 'usage' | 'speed' | 'responseDurationMs' | 'timestamp'>

/** The chat as Markdown: what was asked and answered, with each tool call as one line. Thinking is left out. */
export function chatToMarkdown(title: string, blocks: readonly Block[]): string {
  const out: string[] = [`# ${title.trim() || 'Chat'}`, '']
  let last: 'user' | 'assistant' | null = null
  for (const block of blocks) {
    if (block.type === 'user') {
      out.push('## You', '', block.content.trim(), '')
      last = 'user'
    } else if (block.type === 'text' || block.type === 'tool') {
      if (last !== 'assistant') out.push('## HomeAI', '')
      last = 'assistant'
      if (block.type === 'text') {
        if (block.content.trim()) out.push(block.content.trim(), '')
      } else {
        out.push(`> Used the tool \`${block.toolName ?? 'tool'}\``, '')
      }
    }
  }
  return out.join('\n').replace(/\n{3,}/g, '\n\n').trimEnd() + '\n'
}

export interface ChatStats {
  questions: number
  replies: number
  toolCalls: number
  outputTokens: number
  /** Tokens the model was sent, summed over every model call. */
  inputTokens: number
  cachedTokens: number
  /** Share of the sent tokens that came from the cache, 0 to 100. */
  cachedPercent: number | null
  /** Model calls that read more than 20,000 tokens again (not from the cache). */
  rereads: number
  /** Mean generation speed, tokens per second. */
  speed: number | null
  workMs: number
}

const REREAD_TOKENS = 20_000

export function chatStats(blocks: readonly Block[]): ChatStats {
  const stats: ChatStats = { questions: 0, replies: 0, toolCalls: 0, outputTokens: 0, inputTokens: 0, cachedTokens: 0, cachedPercent: null, rereads: 0, speed: null, workMs: 0 }
  let speedSum = 0
  let speedCount = 0
  let inReply = false
  for (const block of blocks) {
    if (block.type === 'user') {
      stats.questions += 1
      inReply = false
    } else if (block.type === 'text' || block.type === 'tool' || block.type === 'thinking') {
      if (!inReply) stats.replies += 1
      inReply = true
      if (block.type === 'tool') stats.toolCalls += 1
    }
    if (block.usage) {
      stats.outputTokens += block.usage.outputTokens ?? 0
      const sent = block.usage.inputTokens ?? 0
      const cached = block.usage.cachedTokens ?? 0
      stats.inputTokens += sent
      stats.cachedTokens += cached
      if (sent - cached > REREAD_TOKENS) stats.rereads += 1
    }
    if (block.speed?.genTps) {
      speedSum += block.speed.genTps
      speedCount += 1
    }
    if (typeof block.responseDurationMs === 'number') stats.workMs += block.responseDurationMs
  }
  if (stats.inputTokens > 0) stats.cachedPercent = Math.round((stats.cachedTokens / stats.inputTokens) * 100)
  if (speedCount > 0) stats.speed = Math.round(speedSum / speedCount)
  return stats
}

function minutes(ms: number): string {
  const total = Math.round(ms / 1000)
  if (total < 60) return `${total} s`
  const m = Math.floor(total / 60)
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`
}

export function statsText(stats: ChatStats): string {
  const n = (v: number) => v.toLocaleString('en-US')
  const parts = [
    `${n(stats.questions)} ${stats.questions === 1 ? 'message' : 'messages'} from you, ${n(stats.replies)} ${stats.replies === 1 ? 'reply' : 'replies'}, ${n(stats.toolCalls)} tool ${stats.toolCalls === 1 ? 'call' : 'calls'}.`,
    `${n(stats.outputTokens)} tokens written` + (stats.speed ? ` at ${stats.speed} tok/s on average` : '') + (stats.workMs > 0 ? `, ${minutes(stats.workMs)} of work.` : '.'),
  ]
  if (stats.cachedPercent !== null) {
    parts.push(`${stats.cachedPercent}% of what the model was sent came from its cache` + (stats.rereads > 0 ? `; ${n(stats.rereads)} ${stats.rereads === 1 ? 'call' : 'calls'} read over 20,000 tokens again.` : '.'))
  }
  return parts.join(' ')
}

function fileName(title: string): string {
  const printable = Array.from(title, (ch) => (ch.charCodeAt(0) < 32 ? ' ' : ch)).join('')
  const base = printable.replace(/[\\/:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 80)
  return `${base || 'chat'}.md`
}

/** Every message of the open chat, loading the older pages first. */
async function wholeChat(): Promise<{ title: string; blocks: ContentBlock[] } | null> {
  const store = useAgentStore
  if (!store.getState().sessionId) return null
  for (let page = 0; page < 500 && store.getState().hasMore; page++) {
    await store.getState().loadOlderMessages()
  }
  const s = store.getState()
  const stream = s.leadName ? s.agentStreams[s.leadName] : undefined
  if (!stream) return null
  return { title: s.sessionTitle ?? 'Chat', blocks: [...stream.blocks, ...stream.currentBlocks] }
}

const toast = (title: string, description?: string, stay = false) =>
  useToastStore.getState().push({ tone: 'info', title, description }, stay ? null : undefined)

export async function exportChat(): Promise<void> {
  const chat = await wholeChat()
  if (!chat || chat.blocks.length === 0) return void toast('Nothing to save yet')
  const url = URL.createObjectURL(new Blob([chatToMarkdown(chat.title, chat.blocks)], { type: 'text/markdown' }))
  try {
    await tauriDownload(url, fileName(chat.title))
  } finally {
    setTimeout(() => URL.revokeObjectURL(url), 10_000)
  }
}

export async function copyChat(): Promise<void> {
  const chat = await wholeChat()
  if (!chat || chat.blocks.length === 0) return void toast('Nothing to copy yet')
  const ok = await copyText(chatToMarkdown(chat.title, chat.blocks))
  toast(ok ? 'Chat copied' : "Couldn't copy the chat")
}

export async function showChatStats(): Promise<void> {
  const chat = await wholeChat()
  if (!chat || chat.blocks.length === 0) return void toast('No numbers yet')
  toast('This chat', statsText(chatStats(chat.blocks)), true)
}
