/** Compare short English answers independently of the browser locale. */
export function normalizeAnswer(value: string): string {
  return value.trim().toLowerCase().replace(/’/g, "'").replace(/[.!?,;:]+$/g, '')
}
