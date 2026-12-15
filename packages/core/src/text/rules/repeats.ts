import {
  endsWithPunctuationOnly,
  isPlainWord,
  mapLines,
  opensWithQuoteOrNothing,
  splitToken,
  type Token,
} from "../tokens.ts";

const meantTwice = new Set([
  "had",
  "that",
  "very",
  "really",
  "no",
  "bye",
  "ha",
  "so",
  "many",
  "is",
]);

const namesSomething = ({ core }: Token) => core !== "I" && /^\p{Lu}/u.test(core);

const stutters = (previous: string, token: string) => {
  const first = splitToken(previous);
  const second = splitToken(token);
  const repeated = first.core.toLowerCase();
  return (
    first.trailing === "" &&
    opensWithQuoteOrNothing(first) &&
    second.leading === "" &&
    endsWithPunctuationOnly(second) &&
    isPlainWord(first) &&
    repeated === second.core.toLowerCase() &&
    !meantTwice.has(repeated) &&
    !namesSomething(second)
  );
};

const merged = (previous: string, token: string) => {
  const first = splitToken(previous);
  return first.leading + first.core + splitToken(token).trailing;
};

const collapseLine = (tokens: ReadonlyArray<string>) => {
  const kept: Array<string> = [];
  for (const token of tokens) {
    const previous = kept.at(-1);
    if (previous !== undefined && stutters(previous, token))
      kept[kept.length - 1] = merged(previous, token);
    else kept.push(token);
  }
  return kept;
};

export const collapseRepeats = (text: string) => mapLines(text, collapseLine);
