import { type FormEvent, useState } from "react"
import type { Word } from "../bindings/Word.ts"
import { useVocabulary } from "../useVocabulary.ts"

const splitForms = (text: string) => text.split(",").map((form) => form.trim()).filter((form) => form !== "")

const AddWord = ({ onAdd }: { readonly onAdd: (word: Word) => void }) => {
  const [written, setWritten] = useState("")
  const [heard, setHeard] = useState("")
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (written.trim() === "") return
    onAdd({ written: written.trim(), heard: splitForms(heard) })
    setWritten("")
    setHeard("")
  }
  return (
    <form className="add-word" onSubmit={submit}>
      <label>
        <strong>Write it as</strong>
        <input value={written} onChange={(event) => setWritten(event.target.value)} placeholder="Priya" />
      </label>
      <label>
        <strong>Often heard as</strong>
        <input value={heard} onChange={(event) => setHeard(event.target.value)} placeholder="pria, pre ya" />
      </label>
      <button type="submit">Add</button>
    </form>
  )
}

export const Words = () => {
  const { words, error, update } = useVocabulary()
  return (
    <section className="page">
      <h1>Your words</h1>
      <p className="last">
        Names and terms you use. Speechify writes them your way, and fixes the ways it mishears them.
      </p>
      <AddWord onAdd={(word) => update((all) => [...all.filter((each) => each.written !== word.written), word])} />
      {words && words.length === 0 && <p className="last">No words yet.</p>}
      <ul className="words" aria-label="Your words">
        {words?.map((word) => (
          <li key={word.written}>
            <span>
              <strong>{word.written}</strong>
              {word.heard.length > 0 && <small>heard as {word.heard.join(", ")}</small>}
            </span>
            <button
              type="button"
              aria-label={`Remove ${word.written}`}
              onClick={() => update((all) => all.filter((each) => each.written !== word.written))}
            >
              Remove
            </button>
          </li>
        ))}
      </ul>
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  )
}
