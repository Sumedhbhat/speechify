import type { Term } from "./terms.ts";
import { splitToken, type Token } from "./tokens.ts";

const wordPattern = /[^\p{White_Space}]+/gu;
const lineBreak = new RegExp("[\\n\\r\\u2028\\u2029]");
const possessives = ["'s", "’s"];

interface Part {
  readonly lead: string;
  readonly core: string;
  readonly trail: string;
}

interface Phrase {
  readonly parts: ReadonlyArray<Part>;
  readonly written: string;
}

interface Spoken {
  readonly start: number;
  readonly end: number;
  readonly token: Token;
  readonly core: string;
  readonly brokenBefore: boolean;
}

interface Replacement {
  readonly length: number;
  readonly text: string;
}

const wordsOf = (text: string) => text.match(wordPattern) ?? [];

const partOf = (word: string): Part => {
  const token = splitToken(word);
  return { lead: token.leading, core: token.core.toLowerCase(), trail: token.trailing };
};

const sameParts = (first: ReadonlyArray<Part>, second: ReadonlyArray<Part>) =>
  first.length === second.length &&
  first.every((part, index) => {
    const other = second[index];
    return (
      other !== undefined &&
      part.lead === other.lead &&
      part.core === other.core &&
      part.trail === other.trail
    );
  });

const matchesItself = (written: string) => {
  const trimmed = written.trim();
  const [, ...afterFirst] = trimmed;
  return (
    wordsOf(trimmed).length > 1 ||
    afterFirst.some((character) => /\p{Lu}/u.test(character)) ||
    /\P{L}/u.test(trimmed)
  );
};

const formsOf = (term: Term) => [
  ...(matchesItself(term.written) ? [term.written] : []),
  ...term.heard,
];

const phrasesByFirstWord = (terms: ReadonlyArray<Term>) => {
  const phrases: Array<Phrase> = [];
  for (const term of terms.toReversed().filter((each) => each.written.trim() !== "")) {
    for (const form of formsOf(term)) {
      const parts = wordsOf(form).map(partOf);
      const known = phrases.some((phrase) => sameParts(phrase.parts, parts));
      if (parts.length > 0 && !known) phrases.push({ parts, written: term.written.trim() });
    }
  }
  const byFirstWord = new Map<string, Array<Phrase>>();
  for (const phrase of phrases) {
    const key = phrase.parts[0]?.core ?? "";
    byFirstWord.set(key, [...(byFirstWord.get(key) ?? []), phrase]);
  }
  return byFirstWord;
};

const spokenWords = (text: string): ReadonlyArray<Spoken> => {
  let previousEnd = 0;
  return [...text.matchAll(wordPattern)].map((match) => {
    const start = match.index;
    const end = start + match[0].length;
    const brokenBefore = lineBreak.test(text.slice(previousEnd, start));
    previousEnd = end;
    const token = splitToken(match[0]);
    return { start, end, token, core: token.core.toLowerCase(), brokenBefore };
  });
};

const fits = (word: Spoken, part: Part, first: boolean, last: boolean) => {
  const possessive =
    word.core === part.core
      ? ""
      : last
        ? possessives.find((suffix) => word.core === part.core + suffix)
        : undefined;
  const leadingFits = first
    ? word.token.leading.endsWith(part.lead)
    : word.token.leading === part.lead;
  const trailingFits = last
    ? word.token.trailing.startsWith(part.trail)
    : word.token.trailing === part.trail;
  return leadingFits && trailingFits ? possessive : undefined;
};

const replacing = (phrase: Phrase, said: ReadonlyArray<Spoken>, at: number): string | undefined => {
  const last = phrase.parts.length - 1;
  let possessive = "";
  for (const [index, part] of phrase.parts.entries()) {
    const word = said[at + index];
    if (word === undefined || (index > 0 && word.brokenBefore)) return undefined;
    const fit = fits(word, part, index === 0, index === last);
    if (fit === undefined) return undefined;
    possessive = fit;
  }
  const opening = said[at]?.token;
  const closing = said[at + last]?.token;
  const [firstPart, lastPart] = [phrase.parts[0], phrase.parts[last]];
  if (!opening || !closing || !firstPart || !lastPart) return undefined;
  const lead = opening.leading.slice(0, opening.leading.length - firstPart.lead.length);
  const trail = closing.trailing.slice(lastPart.trail.length);
  return `${lead}${phrase.written}${possessive}${trail}`;
};

export const vocabulary = (terms: ReadonlyArray<Term>) => {
  const byFirstWord = phrasesByFirstWord(terms);

  const replacementAt = (said: ReadonlyArray<Spoken>, at: number): Replacement | undefined => {
    const core = said[at]?.core ?? "";
    const bases = possessives
      .filter((suffix) => core.endsWith(suffix))
      .map((suffix) => core.slice(0, -suffix.length));
    let best: Replacement | undefined;
    for (const phrase of [core, ...bases].flatMap((key) => byFirstWord.get(key) ?? [])) {
      const text = replacing(phrase, said, at);
      if (text !== undefined && phrase.parts.length > (best?.length ?? 0))
        best = { length: phrase.parts.length, text };
    }
    return best;
  };

  return (text: string) => {
    const said = spokenWords(text);
    let written = "";
    let copied = 0;
    let at = 0;
    while (at < said.length) {
      const found = replacementAt(said, at);
      const start = said[at]?.start ?? copied;
      const end = said[at + (found?.length ?? 1) - 1]?.end ?? copied;
      if (found !== undefined) {
        written += text.slice(copied, start) + found.text;
        copied = end;
      }
      at += found?.length ?? 1;
    }
    return written + text.slice(copied);
  };
};
