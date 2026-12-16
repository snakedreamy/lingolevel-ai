import { useCallback, useState } from 'react'
import type { AskContext } from '../types'
import { useAskAssistant } from './useAskAssistant'

export interface AskPanel {
  isOpen: boolean
  context: AskContext | null
  session: ReturnType<typeof useAskAssistant>
  /** Open with a snapshot of the page the learner is currently viewing. */
  open: (context?: AskContext | null) => void
  /** Open with page context and immediately ask in a fresh tutor thread. */
  openAndAsk: (context: AskContext, question: string) => void
  close: () => void
}

/** The shell owns tutor history. Each workspace receives only the action it uses. */
export function useAskPanel(args: Parameters<typeof useAskAssistant>[0]): AskPanel {
  const session = useAskAssistant(args)
  const [isOpen, setIsOpen] = useState(false)
  const [context, setContext] = useState<AskContext | null>(null)

  const open = useCallback((next: AskContext | null = null) => {
    if (context?.source !== next?.source || context?.scopeId !== next?.scopeId) session.reset()
    setContext(next)
    setIsOpen(true)
  }, [context?.source, context?.scopeId, session])

  const openAndAsk = useCallback((lessonContext: AskContext, question: string) => {
    setContext(lessonContext)
    setIsOpen(true)
    void session.ask(question, lessonContext, { resetHistory: true })
  }, [session])

  const close = useCallback(() => setIsOpen(false), [])

  return { isOpen, context, session, open, openAndAsk, close }
}
