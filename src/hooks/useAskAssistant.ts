import { useCallback, useRef, useState } from 'react'
import type { AskContext, AskMessage, DifficultyLevel, ThinkingEffort } from '../types'
import { createMessageId } from '../lib/ids'
import { modelOptions, streamSSE } from '../lib/api'

/** Keep follow-ups in the current tutor thread and abort superseded requests. */
export function useAskAssistant(args: { level: DifficultyLevel; modelId: string; thinkingEffort: ThinkingEffort; maxContextMessages?: number }) {
  const { level, modelId, thinkingEffort, maxContextMessages } = args
  const [messages, setMessages] = useState<AskMessage[]>([])
  const [isLoading, setIsLoading] = useState(false)
  const abortRef = useRef<AbortController | null>(null)

  const ask = useCallback(async (question: string, context?: AskContext, options?: { resetHistory?: boolean }) => {
    const q = question.trim()
    if (!q || (isLoading && !options?.resetHistory)) return
    if (options?.resetHistory) abortRef.current?.abort()
    const userMsg: AskMessage = { id: createMessageId('ask-user'), role: 'user', content: q, timestamp: Date.now(), context }
    const assistantId = createMessageId('ask-assistant')
    const assistantMsg: AskMessage = { id: assistantId, role: 'assistant', content: '', timestamp: Date.now(), streaming: true }
    const completeHistory = messages
      .filter((message) => !message.streaming && !message.isFallback && message.content.trim())
      .map(({ role, content }) => ({ role, content }))
    const history = options?.resetHistory
      ? []
      : maxContextMessages === undefined
        ? completeHistory
        : completeHistory.slice(-maxContextMessages)
    setMessages((prev) => options?.resetHistory ? [userMsg, assistantMsg] : [...prev, userMsg, assistantMsg])
    setIsLoading(true)

    const controller = new AbortController()
    abortRef.current = controller

    try {
      await streamSSE('/api/ask',
        { question: q, level, context, history, ...modelOptions(modelId, thinkingEffort) },
        {
          onDelta: (delta) => {
            setMessages((prev) => prev.map((m) => m.id === assistantId ? { ...m, content: m.content + delta } : m))
          },
          onDone: ({ isFallback }) => {
            setMessages((prev) => prev.map((m) => m.id === assistantId ? { ...m, streaming: false, isFallback } : m))
          },
        },
        controller.signal,
      )
    } catch (err) {
      if (controller.signal.aborted) return
      const error = err instanceof Error && err.message === 'ASK_UPSTREAM_UNAVAILABLE'
        ? '这次 AI 没有返回有效的课程讲解，请稍后重试或切换模型。'
        : '答疑服务暂时不可用，请稍后重试。'
      setMessages((prev) => prev.map((m) => m.id === assistantId
        ? { ...m, streaming: false, content: m.content || error, isFallback: true }
        : m))
    } finally {
      if (abortRef.current === controller) {
        setIsLoading(false)
        abortRef.current = null
      }
    }
  }, [level, isLoading, maxContextMessages, messages, modelId, thinkingEffort])

  const reset = useCallback(() => {
    abortRef.current?.abort()
    abortRef.current = null
    setIsLoading(false)
    setMessages([])
  }, [])

  return { messages, isLoading, ask, reset }
}
