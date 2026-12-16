import assert from 'node:assert/strict'
import { isComposingKeyEvent, shouldSendMessage } from './keyboard'

assert.equal(isComposingKeyEvent({ isComposing: true, keyCode: 13 }), true)
assert.equal(isComposingKeyEvent({ isComposing: true, keyCode: 229 }), true)
assert.equal(isComposingKeyEvent({ isComposing: false, keyCode: 229 }), true)
assert.equal(isComposingKeyEvent({ isComposing: false, keyCode: 13 }), false)
assert.equal(isComposingKeyEvent({ isComposing: false, keyCode: 0 }), false)

const enter = { key: 'Enter', isComposing: false, keyCode: 13, ctrlKey: false, metaKey: false, shiftKey: false }
assert.ok(shouldSendMessage(enter, false))
assert.ok(!shouldSendMessage({ ...enter, shiftKey: true }, false))
assert.ok(!shouldSendMessage(enter, true))
assert.ok(shouldSendMessage({ ...enter, ctrlKey: true }, true))
assert.ok(shouldSendMessage({ ...enter, metaKey: true }, true))
assert.ok(!shouldSendMessage({ ...enter, ctrlKey: true, keyCode: 229 }, true))
assert.ok(!shouldSendMessage({ ...enter, isComposing: true }, false))
assert.ok(!shouldSendMessage({ ...enter, key: 'a' }, false))

console.log('Keyboard composition self-test OK')
