import { useCallback, useEffect, useRef, useState } from "react"

export interface Saved<T> {
  readonly value: T | undefined
  readonly error: string | undefined
  readonly update: (change: (current: T) => T) => Promise<boolean>
}

export const useSaved = <T>(load: () => Promise<T>, save: (next: T) => Promise<T>): Saved<T> => {
  const [value, setValue] = useState<T>()
  const [error, setError] = useState<string>()
  const latest = useRef<T | undefined>(undefined)
  const confirmed = useRef<T | undefined>(undefined)
  const queue = useRef<Promise<unknown>>(Promise.resolve())

  useEffect(() => {
    load().then(
      (loaded) => {
        latest.current = loaded
        confirmed.current = loaded
        setValue(loaded)
      },
      (cause: unknown) => setError(String(cause))
    )
  }, [load])

  const update = useCallback((change: (current: T) => T) => {
    if (latest.current === undefined) return Promise.resolve(false)
    const next = change(latest.current)
    latest.current = next
    setValue(next)
    const saved = queue.current.then(() =>
      save(next).then(
        (stored) => {
          confirmed.current = stored
          if (latest.current !== next) return true
          latest.current = stored
          setValue(stored)
          setError(undefined)
          return true
        },
        (cause: unknown) => {
          if (latest.current !== next) return false
          latest.current = confirmed.current
          setValue(confirmed.current)
          setError(`Could not save: ${String(cause)}`)
          return false
        }
      )
    )
    queue.current = saved
    return saved
  }, [save])

  return { value, error, update }
}
