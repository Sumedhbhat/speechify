import { useEffect, useState } from "react"
import type { Entry } from "../bindings/Entry.ts"
import { EvenGrid } from "../EvenGrid.tsx"
import { loadHistory } from "../library.ts"
import { tilesFor } from "../tiles.ts"

const historyShown = 200

const timeOf = (at: number) => new Date(at).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })

interface Loaded {
  readonly entries: ReadonlyArray<Entry>
  readonly at: number
}

let lastLoaded: Loaded | undefined

const useHistory = () => {
  const [loaded, setLoaded] = useState<Loaded | undefined>(lastLoaded)
  const [error, setError] = useState<string>()
  useEffect(() => {
    loadHistory().then(
      (entries) => {
        lastLoaded = { entries, at: Date.now() }
        setLoaded(lastLoaded)
      },
      (cause: unknown) => setError(String(cause))
    )
  }, [])
  return { loaded, error }
}

export const History = () => {
  const { loaded, error } = useHistory()
  const entries = loaded?.entries ?? []
  return (
    <section className="page">
      <h1>History</h1>
      <EvenGrid label="Totals">
        {tilesFor(entries, loaded?.at ?? 0).map((tile) => (
          <li className="tile" key={tile.label}>
            <span className="tile-value">{tile.value}</span>
            <span className="tile-label">{tile.label}</span>
          </li>
        ))}
      </EvenGrid>
      <p className="last">Totals cover your latest {historyShown} dictations.</p>
      {error && <p className="error" role="alert">{error}</p>}
      {loaded && entries.length === 0 && !error && <p className="last">Nothing dictated yet.</p>}
      <ol className="history" aria-label="Dictations">
        {entries.map((entry) => (
          <li key={`${entry.at}-${entry.text}`}>
            <time dateTime={new Date(entry.at).toISOString()}>{timeOf(entry.at)}</time>
            <p>{entry.text}</p>
          </li>
        ))}
      </ol>
    </section>
  )
}
