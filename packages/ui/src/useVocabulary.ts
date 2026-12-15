import { useCallback, useEffect, useRef, useState } from "react"
import type { Word } from "./bindings/Word.ts"
import { loadVocabulary, saveVocabulary } from "./library.ts"

export const useVocabulary = () => {
  const [words, setWords] = useState<ReadonlyArray<Word>>()
  const [error, setError] = useState<string>()
  const latest = useRef<ReadonlyArray<Word> | undefined>(undefined)
  const confirmed = useRef<ReadonlyArray<Word> | undefined>(undefined)
  const queue = useRef<Promise<unknown>>(Promise.resolve())

  useEffect(() => {
    loadVocabulary().then(
      (loaded) => {
        latest.current = loaded
        confirmed.current = loaded
        setWords(loaded)
      },
      (cause: unknown) => setError(String(cause))
    )
  }, [])

  const update = useCallback((change: (words: ReadonlyArray<Word>) => ReadonlyArray<Word>) => {
    if (!latest.current) return
    const next = change(latest.current)
    latest.current = next
    setWords(next)
    queue.current = queue.current.then(() =>
      saveVocabulary(next).then(
        () => {
          confirmed.current = next
          if (latest.current === next) setError(undefined)
        },
        (cause: unknown) => {
          if (latest.current !== next) return
          latest.current = confirmed.current
          setWords(confirmed.current)
          setError(`Could not save: ${String(cause)}`)
        }
      )
    )
  }, [])

  return { words, error, update }
}
