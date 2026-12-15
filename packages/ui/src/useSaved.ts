import { useCallback, useEffect, useRef, useState } from "react"

export interface Saved<T> {
  readonly value: T | undefined
  readonly error: string | undefined
  readonly update: (change: (current: T) => T) => void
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
    if (latest.current === undefined) return
    const next = change(latest.current)
    latest.current = next
    setValue(next)
    queue.current = queue.current.then(() =>
      save(next).then(
        (stored) => {
          confirmed.current = stored
          if (latest.current !== next) return
          latest.current = stored
          setValue(stored)
          setError(undefined)
        },
        (cause: unknown) => {
          if (latest.current !== next) return
          latest.current = confirmed.current
          setValue(confirmed.current)
          setError(`Could not save: ${String(cause)}`)
        }
      )
    )
  }, [save])

  return { value, error, update }
}
