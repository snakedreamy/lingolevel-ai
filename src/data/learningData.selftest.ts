import assert from 'node:assert/strict'
import { DIFFICULTY_LEVELS, isDifficultyLevel } from '../types'
import { LEVELS } from './levels'
import { validateLearningCurriculum } from './learningCurriculum'
import { LEARNING_LESSONS, LESSON_BY_ID, validateLearningLessons } from './learningLessons'
import { isCompletePractice, scoreLesson } from '../lib/learningPractice'
import { normalizeAnswer } from '../lib/normalizeAnswer'

validateLearningCurriculum()
validateLearningLessons()
assert.deepEqual(LEVELS.map((level) => level.id), [...DIFFICULTY_LEVELS])
assert.ok(DIFFICULTY_LEVELS.every(isDifficultyLevel))
assert.equal(isDifficultyLevel('unknown'), false)

for (const lesson of LEARNING_LESSONS) {
  assert.ok(isCompletePractice(lesson, { activities: lesson.activities, isFallback: true }), lesson.id)
}

for (const id of ['lesson-a1-sentence-svo', 'lesson-a1-negative-question']) {
  const lesson = LESSON_BY_ID.get(id)
  assert.ok(lesson)
  const { activities } = lesson
  assert.equal(activities.length, 5)
  const single = activities.filter((item) => item.type !== 'input')
  assert.equal(single.length, 4)
  assert.ok(isCompletePractice(lesson, { activities: single }))
  assert.ok(!isCompletePractice(lesson, { activities }))
  assert.ok(!isCompletePractice(lesson, { activities: single, isFallback: true }))
  assert.ok(!isCompletePractice(lesson, { activities: activities.slice(0, 4) }))
  assert.ok(!isCompletePractice(lesson, { activities: single.map((item) => ({ ...item, id: 'duplicate' })) }))

  const points = Object.fromEntries(activities.map((item) => [item.id, item.type === 'input' ? 0 : 100]))
  const result = scoreLesson(activities, points)
  assert.equal(result.scores.construction, 50)
  assert.equal(result.mastered, true)
  assert.equal(result.reviewDays, 3)
  assert.equal(scoreLesson(activities, {}).reviewDays, 1)
  assert.equal(scoreLesson(activities, Object.fromEntries(activities.map((item) => [item.id, 100]))).reviewDays, 7)
}

assert.equal(normalizeAnswer('  I DON’T KNOW?! '), "i don't know")
assert.notEqual(normalizeAnswer("don't"), normalizeAnswer('dont'))
console.log('Learning data self-test OK')
