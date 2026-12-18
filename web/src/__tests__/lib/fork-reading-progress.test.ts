import { describe, expect, test } from 'bun:test'
import { readingProgress, readingText } from '@/lib/fork-reading-progress'

describe('readingProgress', () => {
  test('reads the newest progress line and estimates the time left', () => {
    const p = readingProgress(['[strata] done: 201 tokens', '[strata] reading the prompt: 151,533 of 303,067 tokens, 80 s so far'])
    expect(p).toEqual({ read: 151_533, total: 303_067, percent: 49, secondsLeft: 80 })
    expect(readingText(p!)).toBe('Reading the chat: 152K of 303K tokens (49%), about 80 s left')
  })
  test('long waits are told in minutes', () => {
    expect(readingText({ read: 10_000, total: 310_000, percent: 3, secondsLeft: 150 })).toBe('Reading the chat: 10K of 310K tokens (3%), about 3 min left')
  })
  test('says nothing once the model answers, for a short prompt, or when the read is over', () => {
    expect(readingProgress(['[strata] reading the prompt: 100 of 300,000 tokens, 1 s so far', '[strata] thinking: 91 of budget 558918'])).toBeNull()
    expect(readingProgress(['[strata] reading the prompt: 1,000 of 4,000 tokens, 1 s so far'])).toBeNull()
    expect(readingProgress(['[strata] reading the prompt: 303,063 of 303,067 tokens, 163 s so far'])).toBeNull()
    expect(readingProgress([])).toBeNull()
  })
})
