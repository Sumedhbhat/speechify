import { useCallback, useEffect, useRef, useState } from "react"
import type { Settings } from "./bindings/Settings.ts"
import { loadSettings, saveSettings } from "./library.ts"

export const useSettings = () => {
  const [settings, setSettings] = useState<Settings>()
  const [error, setError] = useState<string>()
  const saved = useRef<Settings | undefined>(undefined)

  useEffect(() => {
    loadSettings().then(
      (loaded) => {
        saved.current = loaded
        setSettings(loaded)
      },
      (cause: unknown) => setError(String(cause))
    )
  }, [])

  const change = useCallback((changes: Partial<Settings>) => {
    if (!saved.current) return
    const next = { ...saved.current, ...changes }
    setSettings(next)
    saveSettings(next).then(
      () => {
        saved.current = next
        setError(undefined)
      },
      (cause: unknown) => {
        setSettings(saved.current)
        setError(`Could not save: ${String(cause)}`)
      }
    )
  }, [])

  return { settings, error, change }
}
