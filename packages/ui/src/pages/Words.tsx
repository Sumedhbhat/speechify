import { type FormEvent, useState } from "react"
import type { Term } from "../bindings/Term.ts"
import type { Saved } from "../useSaved.ts"

type Terms = ReadonlyArray<Term>

const splitForms = (text: string) => text.split(",").map((form) => form.trim()).filter((form) => form !== "")

const AddTerm = ({ onAdd }: { readonly onAdd: ((term: Term) => Promise<boolean>) | undefined }) => {
  const [written, setWritten] = useState("")
  const [heard, setHeard] = useState("")
  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!onAdd || written.trim() === "") return
    const draft = { written, heard }
    setWritten("")
    setHeard("")
    void onAdd({ written: written.trim(), heard: splitForms(heard) }).then((saved) => {
      if (saved) return
      setWritten((now) => now === "" ? draft.written : now)
      setHeard((now) => now === "" ? draft.heard : now)
    })
  }
  return (
    <form className="add-word" onSubmit={submit}>
      <label>
        <strong>Write it as</strong>
        <input value={written} onChange={(event) => setWritten(event.target.value)} placeholder="Priya" />
      </label>
      <label>
        <strong>Often heard as</strong>
        <input value={heard} onChange={(event) => setHeard(event.target.value)} placeholder="priya, pre ya" />
      </label>
      <button type="submit" disabled={!onAdd}>Add</button>
    </form>
  )
}

export const Words = ({ saved }: { readonly saved: Saved<Terms> }) => {
  const { value: terms, error, update } = saved
  const add = (term: Term) => update((all) => [...all, term])
  const remove = (written: string) => update((all) => all.filter((each) => each.written !== written))
  return (
    <section className="page">
      <h1>Your words</h1>
      <p className="last">
        Names and terms you use, and the ways Speechify mishears them. An ordinary word like Priya or Will is only
        changed where it is heard as one of the forms you give; a spelling like iPhone, C++ or New York also fixes its
        own case. Adding a word again adds to its forms.
      </p>
      <AddTerm onAdd={terms ? add : undefined} />
      {terms && terms.length === 0 && <p className="last">No words yet.</p>}
      <ul className="words" aria-label="Your words">
        {terms?.map((term, index) => (
          <li key={`${index}:${term.written}`}>
            <span>
              <strong>{term.written}</strong>
              {term.heard.length > 0 && <small>heard as {term.heard.join(", ")}</small>}
            </span>
            <button type="button" aria-label={`Remove ${term.written}`} onClick={() => remove(term.written)}>
              Remove
            </button>
          </li>
        ))}
      </ul>
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  )
}
