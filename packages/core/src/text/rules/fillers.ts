import {
  capitaliseIfPlain,
  endsSentence,
  endsWeakly,
  endsWithPunctuationOnly,
  mapLines,
  splitToken,
  type Token,
} from "../tokens.ts";

const fillers = new Set(["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"]);

const isShouted = ({ core }: Token) =>
  [...core].length > 1 && core === core.toUpperCase() && core !== core.toLowerCase();

const isFiller = (word: Token) =>
  word.leading === "" &&
  endsWithPunctuationOnly(word) &&
  !isShouted(word) &&
  fillers.has(word.core.toLowerCase());

const withSentenceEnd = (previous: string, ending: string) => {
  const kept = splitToken(previous);
  if (!endsSentence(ending) || !endsWeakly(kept)) return previous;
  return previous.slice(0, previous.length - kept.trailing.length) + ending;
};

const opensSentence = (previous: string | undefined, filler: Token) =>
  (previous === undefined || endsSentence(splitToken(previous).trailing)) &&
  /^\p{Lu}/u.test(filler.core);

const removeFromLine = (tokens: ReadonlyArray<string>) => {
  const kept: Array<string> = [];
  let capitalOwed = false;
  for (const token of tokens) {
    const word = splitToken(token);
    const previous = kept.at(-1);
    if (!isFiller(word)) {
      kept.push(capitalOwed ? capitaliseIfPlain(token) : token);
      capitalOwed = false;
      continue;
    }
    capitalOwed ||= opensSentence(previous, word);
    if (previous !== undefined) kept[kept.length - 1] = withSentenceEnd(previous, word.trailing);
  }
  return kept;
};

export const removeFillers = (text: string) => mapLines(text, removeFromLine);
