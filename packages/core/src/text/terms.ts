import { Schema } from "effect";

export const Term = Schema.Struct({ written: Schema.String, heard: Schema.Array(Schema.String) });
export type Term = typeof Term.Type;

const normal = (text: string) =>
  text
    .split(/\p{White_Space}+/u)
    .filter((word) => word !== "")
    .join(" ");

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
    const unclaimed = (form: string) =>
      !same(form, written) && !heard.some((claimed) => same(claimed, form));
    kept = kept
      .filter((each) => each !== earlier)
      .map((each) => ({ ...each, heard: each.heard.filter(unclaimed) }));
    kept.push({ written, heard });
  }
  return kept;
};
