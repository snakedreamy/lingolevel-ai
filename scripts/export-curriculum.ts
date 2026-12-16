import { mkdirSync, writeFileSync } from 'node:fs'
import { LEARNING_CONCEPTS as concepts, validateLearningCurriculum } from '../src/data/learningCurriculum'
import { LEARNING_LESSONS as lessons, validateLearningLessons } from '../src/data/learningLessons'

validateLearningCurriculum()
validateLearningLessons()

const count = lessons.reduce((n, lesson) => n + lesson.activities.length, 0)
const directory = new URL('../backend/generated/', import.meta.url)
mkdirSync(directory, { recursive: true })
writeFileSync(new URL('curriculum.json', directory), JSON.stringify({ concepts, lessons }), 'utf8')
console.log(`Exported ${concepts.length} concepts, ${lessons.length} lessons and ${count} activities`)
