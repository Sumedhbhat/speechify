import { useEffect, useRef, useState } from "react"
import type { Settings as Choices } from "../bindings/Settings.ts"
import { loadSettings, saveSettings } from "../library.ts"

const switches: ReadonlyArray<{ readonly key: keyof Choices; readonly label: string; readonly hint: string }> = [
  { key: "cleanup", label: "Clean up text", hint: "Remove fillers like “um” and repeated words before pasting." },
  { key: "bar", label: "Show the bar", hint: "Show the live text near the bottom of the screen while dictating." }
]

export const Settings = () => {
  const [choices, setChoices] = useState<Choices>()
  const [error, setError] = useState<string>()
  const saved = useRef<Choices | undefined>(undefined)

  useEffect(() => {
    loadSettings().then(
      (loaded) => {
        saved.current = loaded
        setChoices(loaded)
      },
      (cause: unknown) => setError(String(cause))
    )
  }, [])

  const change = (key: keyof Choices, value: boolean) => {
    if (!choices) return
    const next = { ...choices, [key]: value }
    setChoices(next)
    saveSettings(next).then(
      () => {
        saved.current = next
        setError(undefined)
      },
      (cause: unknown) => {
        setChoices(saved.current)
        setError(`Could not save: ${String(cause)}`)
      }
    )
  }

  return (
    <section className="page">
      <h1>Settings</h1>
      {choices && switches.map(({ key, label, hint }) => (
        <label className="switch" key={key}>
          <input type="checkbox" checked={choices[key]} onChange={(event) => change(key, event.target.checked)} />
          <span>
            <strong>{label}</strong>
            <small>{hint}</small>
          </span>
        </label>
      ))}
      <p className="last">Changes apply from the next dictation.</p>
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  )
}
