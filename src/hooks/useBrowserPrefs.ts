import { useEffect, useState } from 'react'
import type { BrowserPrefs, ThinkingEffort } from '../types'
import { BROWSER_PREFS_KEY, DEFAULT_BROWSER_PREFS, isDifficultyLevel } from '../types'
import { fetchServerConfig, type ServerConfig } from '../lib/api'
import { isStoredRecord, loadStoredJson, saveStoredJson } from '../lib/storage'

const VALID_THINKING_EFFORTS = new Set<ThinkingEffort>(['', 'low', 'medium', 'high', 'xhigh', 'max'])

function normalizeBrowserPrefs(v: unknown): Omit<BrowserPrefs, 'theme'> {
  const defaults = { ...DEFAULT_BROWSER_PREFS }
  if (!isStoredRecord(v)) return defaults
  return {
    ...defaults,
    scenarioId: typeof v.scenarioId === 'string' ? v.scenarioId : defaults.scenarioId,
    level: isDifficultyLevel(v.level) ? v.level : defaults.level,
    modelId: typeof v.modelId === 'string' ? v.modelId.trim() : defaults.modelId,
    thinkingEffort: typeof v.thinkingEffort === 'string' && VALID_THINKING_EFFORTS.has(v.thinkingEffort as ThinkingEffort)
      ? (v.thinkingEffort as ThinkingEffort) : defaults.thinkingEffort,
    speechAccent: v.speechAccent === 'us' || v.speechAccent === 'uk' ? v.speechAccent : defaults.speechAccent,
    speechSpeed: typeof v.speechSpeed === 'number' && Number.isFinite(v.speechSpeed)
      ? Math.round(Math.min(1.5, Math.max(0.5, v.speechSpeed)) * 10) / 10
      : defaults.speechSpeed,
    sendOnCtrlEnter: v.sendOnCtrlEnter === true,
  }
}

/** Subscribe to the pre-paint controller without persisting system-driven changes. */
function useTheme(): ['light' | 'dark', (next: 'light' | 'dark') => void] {
  const [theme, setThemeState] = useState<'light' | 'dark'>(() =>
    window.__theme?.get() ?? (window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'))

  useEffect(() => window.__theme?.subscribe(setThemeState), [])

  const setTheme = (next: 'light' | 'dark') => {
    window.__theme?.set(next)
    setThemeState(next)
  }
  return [theme, setTheme]
}

/** Keep non-secret preferences locally, but honor the server model list. */
export function useBrowserPrefs() {
  const [stored, setStored] = useState<Omit<BrowserPrefs, 'theme'>>(() =>
    normalizeBrowserPrefs(loadStoredJson<unknown>(BROWSER_PREFS_KEY, null)))
  const [theme, setTheme] = useTheme()
  const [serverConfig, setServerConfig] = useState<ServerConfig | null>(null)
  const [serverConfigError, setServerConfigError] = useState(false)

  useEffect(() => { saveStoredJson(BROWSER_PREFS_KEY, stored) }, [stored])

  useEffect(() => {
    let active = true
    fetchServerConfig()
      .then((cfg) => {
        if (!active) return
        setServerConfig(cfg)
        setServerConfigError(false)
        setStored((current) => cfg.availableModels.includes(current.modelId) || !current.modelId
          ? current
          : { ...current, modelId: '' })
      })
      .catch(() => { if (active) { setServerConfig(null); setServerConfigError(true) } })
    return () => { active = false }
  }, [])

  const prefs: BrowserPrefs = { ...stored, theme }
  const setPrefs: React.Dispatch<React.SetStateAction<BrowserPrefs>> = (update) => {
    const next = typeof update === 'function' ? update(prefs) : update
    const { theme: nextTheme, ...rest } = next
    if (nextTheme !== theme) setTheme(nextTheme)
    setStored(normalizeBrowserPrefs(rest))
  }

  return { prefs, setPrefs, serverConfig, serverConfigError }
}
