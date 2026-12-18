import { describe, expect, test } from 'bun:test'
import { chatStats, chatToMarkdown, statsText } from '@/lib/fork-chat-tools'

const blocks = [
  { type: 'user' as const, content: 'What is in this folder?' },
  { type: 'thinking' as const, content: 'I should list it.' },
  { type: 'tool' as const, content: '', toolName: 'shell', usage: { outputTokens: 50, costUsd: 0, inputTokens: 1000, cachedTokens: 900 }, speed: { genTps: 100 } },
  { type: 'text' as const, content: 'Two files.', usage: { outputTokens: 150, costUsd: 0, inputTokens: 1200, cachedTokens: 1100 }, speed: { genTps: 200 }, responseDurationMs: 4000 },
  { type: 'user' as const, content: 'Thanks' },
  { type: 'text' as const, content: 'Welcome.', usage: { outputTokens: 10, costUsd: 0, inputTokens: 300_000, cachedTokens: 9000 }, responseDurationMs: 170_000 },
]

describe('chatToMarkdown', () => {
  test('keeps questions, answers and tool names, and leaves thinking out', () => {
    expect(chatToMarkdown('My chat', blocks)).toBe(
      '# My chat\n\n## You\n\nWhat is in this folder?\n\n## HomeAI\n\n> Used the tool `shell`\n\nTwo files.\n\n## You\n\nThanks\n\n## HomeAI\n\nWelcome.\n',
    )
  })
  test('an empty title becomes Chat', () => {
    expect(chatToMarkdown('  ', [])).toBe('# Chat\n')
  })
})

describe('chatStats', () => {
  test('counts messages, tokens, cache use, re-reads and speed', () => {
    const stats = chatStats(blocks)
    expect(stats).toMatchObject({ questions: 2, replies: 2, toolCalls: 1, outputTokens: 210, inputTokens: 302_200, cachedTokens: 11_000, cachedPercent: 4, rereads: 1, speed: 150, workMs: 174_000 })
    expect(statsText(stats)).toBe(
      '2 messages from you, 2 replies, 1 tool call. 210 tokens written at 150 tok/s on average, 2 min of work. 4% of what the model was sent came from its cache; 1 call read over 20,000 tokens again.',
    )
  })
  test('a chat with no numbers says so little', () => {
    expect(statsText(chatStats([{ type: 'user', content: 'hi' }]))).toBe('1 message from you, 0 replies, 0 tool calls. 0 tokens written.')
  })
})
