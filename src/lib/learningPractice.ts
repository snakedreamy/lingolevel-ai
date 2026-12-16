import type { ApplyActivity, LearningActivity, LearningLesson, MasteryDimension } from '../data/learningLessons'
import type { ThinkingEffort } from '../types'
import { modelOptions, postJson } from './api'
import { incrementStoredCounter, isStoredRecord, loadStoredJson, saveStoredJson } from './storage'

export interface LearningPractice {
  activities: LearningActivity[]
  isFallback?: boolean
}

export interface LearningEvaluationResult {
  score: number
  correct: boolean
  feedback: string
  correction: string
  nextStep: string
}

export const DIMENSIONS: Array<{ id: MasteryDimension; label: string }> = [
  { id: 'recognition', label: '识别' }, { id: 'understanding', label: '理解' },
  { id: 'construction', label: '构建' }, { id: 'application', label: '运用' },
]

const REVIEW = {
  fluent: { average: 85, minimum: 70, days: 7 },
  mastered: { average: 70, minimum: 50, days: 3 },
  retryDays: 1,
}

const PRACTICE_HISTORY_LIMIT = 20
const PRACTICE_VARIETY_KEY = 'lingolevel_learning_practice_variety'
const PRACTICE_HISTORY_KEY = 'lingolevel_learning_practice_history'

function loadPracticeHistoryStore(): Record<string, string[]> {
  const stored = loadStoredJson<unknown>(PRACTICE_HISTORY_KEY, null)
  if (!isStoredRecord(stored)) return {}
  const history: Record<string, string[]> = {}
  for (const [conceptId, prompts] of Object.entries(stored)) {
    if (!Array.isArray(prompts)) continue
    history[conceptId] = prompts.filter((prompt): prompt is string => typeof prompt === 'string' && prompt.trim().length > 0).slice(-PRACTICE_HISTORY_LIMIT)
  }
  return history
}

function savePracticeHistory(conceptId: string, prompts: string[]): void {
  const history = loadPracticeHistoryStore()
  saveStoredJson(PRACTICE_HISTORY_KEY, { ...history, [conceptId]: [...(history[conceptId] ?? []), ...prompts].slice(-PRACTICE_HISTORY_LIMIT) })
}

/** Fetch a lesson-bound practice set; never treat fixed prompts as newly generated. */
export async function generateLearningPractice(
  lesson: LearningLesson, modelId: string, thinkingEffort: ThinkingEffort, signal: AbortSignal,
): Promise<LearningPractice> {
  const response = await postJson('/api/learning-practice', {
    conceptId: lesson.conceptId,
    recentPrompts: loadPracticeHistoryStore()[lesson.conceptId] ?? [],
    diversitySeed: incrementStoredCounter(PRACTICE_VARIETY_KEY),
    ...modelOptions(modelId, thinkingEffort),
  }, signal)
  if (!response.ok) throw new Error('LEARNING_PRACTICE_GENERATION_FAILED')
  const practice: LearningPractice = await response.json()
  signal.throwIfAborted()
  if (!isCompletePractice(lesson, practice)) throw new Error('INCOMPLETE_PRACTICE')
  if (!practice.isFallback) savePracticeHistory(lesson.conceptId, practice.activities.map((item) => item.prompt))
  return practice
}

/** An unavailable evaluator must leave the learner's answer ungraded. */
export async function evaluateLearningAnswer(
  { conceptId, activity, answer, modelId, thinkingEffort }: {
    conceptId: string; activity: ApplyActivity; answer: string; modelId: string; thinkingEffort: ThinkingEffort
  },
  signal: AbortSignal,
): Promise<LearningEvaluationResult> {
  const response = await postJson('/api/learning-evaluate', {
    conceptId, activity, answer, ...modelOptions(modelId, thinkingEffort),
  }, signal)
  if (!response.ok) throw new Error('LEARNING_EVALUATION_FAILED')
  return response.json()
}

/** Generated sets have one item per skill; a fixed lesson may teach a skill twice. */
export function isCompletePractice(lesson: LearningLesson, { activities, isFallback }: LearningPractice): boolean {
  if (isFallback !== undefined && typeof isFallback !== 'boolean') return false
  const fixed = isFallback === true
  if (!Array.isArray(activities) || activities.length !== (fixed ? lesson.activities.length : DIMENSIONS.length)) return false
  if (!activities.every((item) => typeof item?.id === 'string' && item.id.trim())) return false
  const ids = new Set(activities.map((item) => item.id))
  const skills = new Set(activities.map((item) => item.dimension))
  return ids.size === activities.length
    && skills.size === DIMENSIONS.length && DIMENSIONS.every(({ id }) => skills.has(id))
    && (!fixed || lesson.activities.every(({ id, dimension }) => activities.some((item) => item.id === id && item.dimension === dimension)))
}

/** Average within each skill first, so extra exercises never change the skill weights. */
export function scoreLesson(activities: LearningActivity[], results: Record<string, number>) {
  const scores = Object.fromEntries(DIMENSIONS.map(({ id }) => {
    const items = activities.filter((item) => item.dimension === id)
    const total = items.reduce((sum, item) => sum + (results[item.id] ?? 0), 0)
    return [id, items.length ? Math.round(total / items.length) : 0]
  })) as Record<MasteryDimension, number>
  const values = Object.values(scores)
  const average = values.reduce((sum, value) => sum + value, 0) / values.length
  const minimum = Math.min(...values)
  const mastered = average >= REVIEW.mastered.average && minimum >= REVIEW.mastered.minimum
  const fluent = average >= REVIEW.fluent.average && minimum >= REVIEW.fluent.minimum
  const reviewDays = fluent ? REVIEW.fluent.days : mastered ? REVIEW.mastered.days : REVIEW.retryDays
  return { scores, mastered, reviewDays }
}

export type LessonResult = ReturnType<typeof scoreLesson>
