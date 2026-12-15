import type { Term } from "./terms.ts";
import { lineBreak, splitToken, type Token, wordPattern, wordsOf } from "./tokens.ts";

const possessives = ["'s", "’s"];

interface Phrase {
  readonly parts: ReadonlyArray<Token>;
  readonly written: string;
  readonly heard: boolean;
}

interface Spoken extends Token {
  readonly start: number;
  readonly end: number;
  readonly brokenBefore: boolean;
}

interface Replacement {
  readonly length: number;
  readonly text: string;
}

const comparable = (token: Token): Token => ({
  ...token,
  core: token.core.normalize("NFC").toLowerCase(),
});

const sameParts = (first: ReadonlyArray<Token>, second: ReadonlyArray<Token>) =>
  first.length === second.length &&
  first.every((part, index) => {
    const other = second[index];
    return (
      other !== undefined &&
      part.leading === other.leading &&
      part.core === other.core &&
      part.trailing === other.trailing
    );
  });

const spelledUnusually = (written: string) => {
  const [first = "", ...rest] = written.normalize("NFC").trim();
  const mixedCase =
    rest.some((character) => /\p{Lu}/u.test(character)) && /\p{Ll}/u.test(first + rest.join(""));
  return wordsOf(written).length > 1 || mixedCase || /\P{L}/u.test(first + rest.join(""));
};

const formsOf = (term: Term) => [
  ...(spelledUnusually(term.written) ? [{ form: term.written, heard: false }] : []),
  ...term.heard.map((form) => ({ form, heard: true })),
];

const phrasesByFirstWord = (terms: ReadonlyArray<Term>) => {
  const phrases: Array<Phrase> = [];
  for (const term of terms.toReversed().filter((each) => each.written.trim() !== "")) {
    for (const { form, heard } of formsOf(term)) {
      const parts = wordsOf(form).map((word) => comparable(splitToken(word)));
      const known = phrases.some((phrase) => sameParts(phrase.parts, parts));
      if (parts.length > 0 && !known) phrases.push({ parts, written: term.written.trim(), heard });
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
    return { ...comparable(splitToken(match[0])), start, end, brokenBefore };
  });
};

const fits = (word: Spoken, part: Token, first: boolean, last: boolean, heard: boolean) => {
  const possessive =
    word.core === part.core
      ? ""
      : last && heard
        ? possessives.find((suffix) => word.core === part.core + suffix)
        : undefined;
  const leadingFits = first ? word.leading.endsWith(part.leading) : word.leading === part.leading;
  const trailingFits = last
    ? word.trailing.startsWith(part.trailing)
    : word.trailing === part.trailing;
  return leadingFits && trailingFits ? possessive : undefined;
};

const replacing = (phrase: Phrase, said: ReadonlyArray<Spoken>, at: number): string | undefined => {
  const last = phrase.parts.length - 1;
  let possessive = "";
  for (const [index, part] of phrase.parts.entries()) {
    const word = said[at + index];
    if (word === undefined || (index > 0 && word.brokenBefore)) return undefined;
    const fit = fits(word, part, index === 0, index === last, phrase.heard);
    if (fit === undefined) return undefined;
    possessive = fit;
  }
  const [opening, closing] = [said[at], said[at + last]];
  const [firstPart, lastPart] = [phrase.parts[0], phrase.parts[last]];
  if (!opening || !closing || !firstPart || !lastPart) return undefined;
  const lead = opening.leading.slice(0, opening.leading.length - firstPart.leading.length);
  const trail = closing.trailing.slice(lastPart.trailing.length);
  return `${lead}${phrase.written}${possessive}${trail}`;
};

export const respell = (terms: ReadonlyArray<Term>) => {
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
