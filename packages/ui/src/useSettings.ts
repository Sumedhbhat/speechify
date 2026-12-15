import { useCallback, useEffect, useRef, useState } from "react"
import type { Settings } from "./bindings/Settings.ts"
import { loadSettings, saveSettings } from "./library.ts"

export const useSettings = () => {
  const [settings, setSettings] = useState<Settings>()
  const [error, setError] = useState<string>()
  const latest = useRef<Settings | undefined>(undefined)
  const confirmed = useRef<Settings | undefined>(undefined)
  const queue = useRef<Promise<unknown>>(Promise.resolve())

  useEffect(() => {
    loadSettings().then(
      (loaded) => {
        latest.current = loaded
        confirmed.current = loaded
        setSettings(loaded)
      },
      (cause: unknown) => setError(String(cause))
    )
  }, [])

  const change = useCallback((changes: Partial<Settings>) => {
    if (!latest.current) return
    const next = { ...latest.current, ...changes }
    latest.current = next
    setSettings(next)
    queue.current = queue.current.then(() =>
      saveSettings(next).then(
        () => {
          confirmed.current = next
          if (latest.current === next) setError(undefined)
        },
        (cause: unknown) => {
          if (latest.current !== next) return
          latest.current = confirmed.current
          setSettings(confirmed.current)
          setError(`Could not save: ${String(cause)}`)
        }
      )
    )
  }, [])

  return { settings, error, change }
}
