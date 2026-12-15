import { Schema } from "effect";
import { type Kept, wordsOf } from "./tokens.ts";

export const Term = Schema.Struct({ written: Schema.String, heard: Schema.Array(Schema.String) });
export type Term = typeof Term.Type;

const normal = (text: string) => wordsOf(text.normalize("NFC")).join(" ");

const same = (first: string, second: string) =>
  normal(first).toLowerCase() === normal(second).toLowerCase();

const distinctForms = (written: string, heard: ReadonlyArray<string>) => {
  const forms: Array<string> = [];
  for (const form of heard) {
    if (form !== "" && normal(form) !== normal(written) && !forms.some((kept) => same(kept, form)))
      forms.push(form);
  }
  return forms;
};

export const resolveTerms = (terms: ReadonlyArray<Term>): ReadonlyArray<Term> => {
  let kept: Array<Term> = [];
  for (const term of terms) {
    const written = term.written.trim();
    if (written === "") continue;
    const earlier = kept.find((each) => same(each.written, written));
    const heard = distinctForms(written, [
      ...(earlier?.heard ?? []),
      ...term.heard.map((form) => form.trim()),
    ]);
    const claimed = (form: string) => same(form, written) || heard.some((each) => same(each, form));
    kept = kept
      .filter((each) => each !== earlier && !claimed(each.written))
      .map((each) => ({ ...each, heard: each.heard.filter((form) => !claimed(form)) }));
    kept.push({ written, heard });
  }
  return kept;
};

export const addTerm = (terms: ReadonlyArray<Term>, term: Term) => resolveTerms([...terms, term]);

export const removeTerm = (terms: ReadonlyArray<Term>, written: string) =>
  terms.filter((term) => !same(term.written, written));

export const spellingsOf = (terms: ReadonlyArray<Term>): Kept =>
  new Set(terms.map((term) => normal(term.written)));
