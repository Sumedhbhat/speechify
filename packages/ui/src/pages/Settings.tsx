import { type KeyboardEvent, useState } from "react"
import type { Key } from "../bindings/Key.ts"
import type { Settings as Choices } from "../bindings/Settings.ts"
import { keyNames, keys } from "../keys.ts"
import type { Saved } from "../useSaved.ts"

type Switch = "cleanup" | "bar" | "handsFree" | "polish" | "keepRecordings" | "learnedWords"
type Field = "polishUrl" | "polishModel"

const switches: ReadonlyArray<{ readonly key: Switch; readonly label: string; readonly hint: string }> = [
  { key: "cleanup", label: "Clean up text", hint: "Remove fillers like “um” and repeated words before pasting." },
  { key: "bar", label: "Show the bar", hint: "Show the live text near the bottom of the screen while dictating." },
  { key: "handsFree", label: "Hands-free", hint: "Tap the key twice to keep listening; tap it once more to paste." },
  {
    key: "polish",
    label: "Polish with a language model",
    hint:
      "After cleanup, a language model you run (Ollama by default) fixes corrections, spoken punctuation and mishearings. Each dictation is sent to the server below; one on another machine needs https. If its answer can't be trusted, the cleaned text is pasted."
  },
  {
    key: "keepRecordings",
    label: "Keep recordings",
    hint:
      "Save each dictation's sound (lossless FLAC) and what the model heard on this computer, so Speechify can learn your voice and words later."
  },
  {
    key: "learnedWords",
    label: "Use learned words",
    hint:
      "Apply the corrections learned from your past dictations, merged from every device that shares the learned folder. Your own words still win."
  }
]

const fields: ReadonlyArray<{ readonly key: Field; readonly label: string }> = [
  { key: "polishUrl", label: "Polishing server" },
  { key: "polishModel", label: "Polishing model" }
]

const TextSetting = ({ label, value, onSave }: { label: string; value: string; onSave: (value: string) => void }) => {
  const [draft, setDraft] = useState(value)
  const save = () => {
    if (draft.trim() === "") setDraft(value)
    else if (draft.trim() !== value) onSave(draft.trim())
  }
  const saveOnEnter = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") save()
  }
  return (
    <label className="choice">
      <strong>{label}</strong>
      <input value={draft} onChange={(event) => setDraft(event.target.value)} onBlur={save} onKeyDown={saveOnEnter} />
    </label>
  )
}

export const Settings = ({ saved }: { readonly saved: Saved<Choices> }) => {
  const { value: settings, error } = saved
  const change = (changes: Partial<Choices>) => saved.update((current) => ({ ...current, ...changes }))
  return (
    <section className="page">
      <h1>Settings</h1>
      {settings && (
        <>
          <label className="choice">
            <strong>Dictation key</strong>
            <select value={settings.key} onChange={(event) => change({ key: event.target.value as Key })}>
              {keys.map((key) => <option key={key} value={key}>{keyNames[key]}</option>)}
            </select>
          </label>
          {switches.map(({ key, label, hint }) => (
            <label className="switch" key={key}>
              <input
                type="checkbox"
                checked={settings[key]}
                onChange={(event) => change({ [key]: event.target.checked })}
              />
              <span>
                <strong>{label}</strong>
                <small>{hint}</small>
              </span>
            </label>
          ))}
          {settings.polish && fields.map(({ key, label }) => (
            <TextSetting
              key={`${key}:${settings[key]}`}
              label={label}
              value={settings[key]}
              onSave={(value) => change({ [key]: value })}
            />
          ))}
        </>
      )}
      <p className="last">Changes apply from the next dictation.</p>
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  )
}
