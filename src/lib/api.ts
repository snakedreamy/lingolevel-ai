import type { ProviderId, ThinkingEffort } from '../types'

export interface ServerConfig {
  version: string
  commit: string
  provider: ProviderId
  chatModel: string
  analyzeModel: string
  availableModels: string[]
  baseUrl: string
  requestTimeoutMs: number
  maxOutputTokens: number
  maxContextMessages: number
  fillBlankBatchSize: number
  fillBlankAttempts: number
}

/** Read the host's public settings; model availability is server-owned. */
export async function fetchServerConfig(): Promise<ServerConfig> {
  const response = await fetch('/api/server-config')
  if (!response.ok) throw new Error('SERVER_CONFIG_UNAVAILABLE')
  return response.json()
}

/** Empty preferences must not override server defaults. */
export function modelOptions(modelId: string, thinkingEffort: ThinkingEffort) {
  return { model: modelId || undefined, thinkingEffort: thinkingEffort || undefined }
}

/** Keep JSON, audio and SSE requests on the same origin; callers own response semantics. */
export function postJson(url: `/api/${string}`, body: unknown, signal: AbortSignal): Promise<Response> {
  return fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
    signal,
  })
}

interface SSEHandlers {
  onDelta: (delta: string) => void
  onDone: (payload: { isFallback?: boolean; timestamp?: number }) => void
}

/** Read the host's single-line JSON events. The first terminal event ends the reply. */
export async function streamSSE(
  url: '/api/chat' | '/api/ask',
  body: unknown,
  handlers: SSEHandlers,
  signal: AbortSignal,
): Promise<void> {
  const res = await postJson(url, body, signal)
  if (!res.ok || !res.body) throw new Error('REQUEST_FAILED')
  const reader = res.body.getReader()
  const decoder = new TextDecoder()
  let buffer = ''
  try {
    while (true) {
      const { done, value } = await reader.read()
      buffer += decoder.decode(value, { stream: !done })
      const events = buffer.split(/\r?\n\r?\n/)
      if (!done) buffer = events.pop() ?? ''
      for (const event of events) {
        const line = event.trim()
        if (!line.startsWith('data:')) continue
        let payload: { type: string; content?: string; isFallback?: boolean; timestamp?: number; message?: string }
        try {
          payload = JSON.parse(line.slice(5))
        } catch {
          continue
        }
        if (payload?.type === 'delta' && typeof payload.content === 'string') handlers.onDelta(payload.content)
        if (payload?.type === 'error') throw new Error(payload.message ?? 'UNKNOWN_ERROR')
        if (payload?.type === 'done') {
          handlers.onDone({ isFallback: payload.isFallback, timestamp: payload.timestamp })
          return
        }
      }
      if (done) throw new Error('STREAM_CLOSED_UNEXPECTEDLY')
    }
  } finally {
    await reader.cancel().catch(() => undefined)
    reader.releaseLock()
  }
}
