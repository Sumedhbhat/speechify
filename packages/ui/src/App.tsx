import { useEffect, useReducer } from "react"
import { connect } from "./bridge.ts"
import { initial, next, type Status } from "./status.ts"

const headline: Record<Status["phase"], string> = {
  starting: "Starting",
  downloading: "Downloading the speech model",
  loading: "Loading the speech model",
  ready: "Hold Right Shift and speak",
  listening: "Listening",
  failed: "Speechify stopped"
}

const percent = (progress = 0) => `${Math.floor(progress * 100)}%`

export const App = () => {
  const [status, dispatch] = useReducer(next, initial)

  useEffect(() => {
    const unlisten = connect(dispatch)
    return () => void unlisten.then((stop) => stop())
  }, [])

  return (
    <main className="app" data-phase={status.phase}>
      <h1 aria-live="polite">{headline[status.phase]}</h1>
      {status.phase === "downloading" && (
        <progress aria-label="Download" max={1} value={status.progress ?? 0}>{percent(status.progress)}</progress>
      )}
      {status.live && (
        <p className="live" aria-label="Live text">
          {status.live.committed}
          <span className="tentative">{status.live.tentative}</span>
        </p>
      )}
      {status.last && !status.live && <p className="last" aria-label="Last dictation">{status.last}</p>}
      {status.error && <p className="error" role="alert">{status.error}</p>}
    </main>
  )
}
