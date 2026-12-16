import { useCallback, useEffect, useMemo, useState } from 'react'
import { LEARNING_CONCEPTS, LEARNING_ROUTES } from '../data/learningCurriculum'
import type { LessonResult } from '../lib/learningPractice'
import { isStoredRecord, loadStoredJson, saveStoredJson } from '../lib/storage'

export type LearningStatus = 'not_started' | 'learning' | 'completed'

export interface ConceptLearningProgress {
  conceptId: string
  status: LearningStatus
  recognitionScore: number
  understandingScore: number
  constructionScore: number
  applicationScore: number
  attempts: number
  lastStudiedAt?: string
  nextReviewAt?: string
}

interface StoredLearningState {
  version: 1
  selectedRouteId: string
  progress: Record<string, ConceptLearningProgress>
}

const STORAGE_KEY = 'lingolevel_system_learning'
const EMPTY_STATE: StoredLearningState = { version: 1, selectedRouteId: 'sentence-building', progress: {} }
const CONCEPT_IDS = new Set(LEARNING_CONCEPTS.map((concept) => concept.id))
const ROUTE_IDS = new Set(LEARNING_ROUTES.map((route) => route.id))
const LEARNING_STATUSES = new Set<LearningStatus>(['not_started', 'learning', 'completed'])

function score(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 0
}

function storedDate(value: unknown): string | undefined {
  return typeof value === 'string' && !Number.isNaN(Date.parse(value)) ? value : undefined
}

function normalizeProgress(conceptId: string, value: unknown): ConceptLearningProgress {
  if (!isStoredRecord(value)) return emptyProgress(conceptId)
  const item = value
  return {
    conceptId,
    status: typeof item.status === 'string' && LEARNING_STATUSES.has(item.status as LearningStatus)
      ? item.status as LearningStatus
      : 'not_started',
    recognitionScore: score(item.recognitionScore),
    understandingScore: score(item.understandingScore),
    constructionScore: score(item.constructionScore),
    applicationScore: score(item.applicationScore),
    attempts: typeof item.attempts === 'number' && Number.isSafeInteger(item.attempts) && item.attempts >= 0 ? item.attempts : 0,
    lastStudiedAt: storedDate(item.lastStudiedAt),
    nextReviewAt: storedDate(item.nextReviewAt),
  }
}

function loadState(): StoredLearningState {
  const stored = loadStoredJson<unknown>(STORAGE_KEY, null)
  if (!isStoredRecord(stored)) return { ...EMPTY_STATE, progress: {} }
  const value = stored
  if (value.version !== 1) return { ...EMPTY_STATE, progress: {} }
  const progress: Record<string, ConceptLearningProgress> = {}
  if (isStoredRecord(value.progress)) {
    for (const [conceptId, item] of Object.entries(value.progress)) {
      if (CONCEPT_IDS.has(conceptId)) progress[conceptId] = normalizeProgress(conceptId, item)
    }
  }
  return {
    version: 1,
    selectedRouteId: typeof value.selectedRouteId === 'string' && ROUTE_IDS.has(value.selectedRouteId)
      ? value.selectedRouteId
      : EMPTY_STATE.selectedRouteId,
    progress,
  }
}

function emptyProgress(conceptId: string): ConceptLearningProgress {
  return {
    conceptId,
    status: 'not_started',
    recognitionScore: 0,
    understandingScore: 0,
    constructionScore: 0,
    applicationScore: 0,
    attempts: 0,
  }
}

/** Keep course progress and review scheduling separate from other workspaces. */
export function useSystemLearning() {
  const [state, setState] = useState<StoredLearningState>(loadState)
  const [persistenceWarning, setPersistenceWarning] = useState<string | null>(null)

  useEffect(() => {
    const saved = saveStoredJson(STORAGE_KEY, state)
    setPersistenceWarning(saved ? null : '浏览器无法保存学习进度，刷新页面后本次进度可能丢失。')
  }, [state])

  const setSelectedRouteId = useCallback((selectedRouteId: string) => {
    setState((current) => ({ ...current, selectedRouteId }))
  }, [])

  const startConcept = useCallback((conceptId: string) => {
    setState((current) => {
      const existing = current.progress[conceptId] ?? emptyProgress(conceptId)
      return {
        ...current,
        progress: {
          ...current.progress,
          [conceptId]: { ...existing, status: existing.status === 'completed' ? 'completed' : 'learning', lastStudiedAt: new Date().toISOString() },
        },
      }
    })
  }, [])

  const completeLesson = useCallback((conceptId: string, { scores, mastered, reviewDays }: LessonResult) => {
    setState((current) => {
      const existing = current.progress[conceptId] ?? emptyProgress(conceptId)
      const now = new Date()
      const nextReview = new Date(now)
      nextReview.setDate(nextReview.getDate() + reviewDays)
      return {
        ...current,
        progress: {
          ...current.progress,
          [conceptId]: {
            ...existing,
            status: mastered ? 'completed' : 'learning',
            recognitionScore: Math.max(existing.recognitionScore, scores.recognition),
            understandingScore: Math.max(existing.understandingScore, scores.understanding),
            constructionScore: Math.max(existing.constructionScore, scores.construction),
            applicationScore: Math.max(existing.applicationScore, scores.application),
            attempts: existing.attempts + 1,
            lastStudiedAt: now.toISOString(),
            nextReviewAt: nextReview.toISOString(),
          },
        },
      }
    })
  }, [])

  const dueReviews = useMemo(() => {
    const now = Date.now()
    return Object.values(state.progress)
      .filter((item) => item.nextReviewAt && new Date(item.nextReviewAt).getTime() <= now)
      .sort((a, b) => (a.nextReviewAt ?? '').localeCompare(b.nextReviewAt ?? ''))
  }, [state.progress])

  const suggestedConceptId = useMemo(() => {
    const available = LEARNING_CONCEPTS.filter((concept) => concept.lessonId)
    return dueReviews[0]?.conceptId
      ?? available.find((concept) => state.progress[concept.id]?.status === 'learning')?.id
      ?? available.find((concept) => state.progress[concept.id]?.status !== 'completed')?.id
  }, [dueReviews, state.progress])

  return {
    selectedRouteId: state.selectedRouteId,
    progress: state.progress,
    persistenceWarning,
    dueReviews,
    suggestedConceptId,
    setSelectedRouteId,
    startConcept,
    completeLesson,
    getProgress: (conceptId: string) => state.progress[conceptId] ?? emptyProgress(conceptId),
  }
}
