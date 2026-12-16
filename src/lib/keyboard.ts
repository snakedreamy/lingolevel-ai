/** Both signals occur during IME composition across browsers. */
export function isComposingKeyEvent(event: Pick<KeyboardEvent, 'isComposing' | 'keyCode'>): boolean {
  return event.isComposing || event.keyCode === 229
}

/** Both composers must honor the same newline preference and IME guard. */
export function shouldSendMessage(
  event: Pick<KeyboardEvent, 'key' | 'isComposing' | 'keyCode' | 'ctrlKey' | 'metaKey' | 'shiftKey'>,
  sendOnCtrlEnter: boolean,
): boolean {
  return event.key === 'Enter' && !isComposingKeyEvent(event)
    && (sendOnCtrlEnter ? event.ctrlKey || event.metaKey : !event.shiftKey)
}
