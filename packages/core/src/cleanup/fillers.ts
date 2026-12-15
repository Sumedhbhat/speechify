import {
  endsSentence,
  endsWeakly,
  endsWithPunctuationOnly,
  mapLines,
  splitWord,
  type Word,
} from "./words.ts";

const fillers = new Set(["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"]);

const isFiller = (word: Word) =>
  word.leading === "" && endsWithPunctuationOnly(word) && fillers.has(word.core.toLowerCase());

const withSentenceEnd = (previous: string, ending: string) => {
  const kept = splitWord(previous);
  if (!endsSentence(ending) || !endsWeakly(kept)) return previous;
  return previous.slice(0, previous.length - kept.trailing.length) + ending;
};

const removeFromLine = (tokens: ReadonlyArray<string>) => {
  const kept: Array<string> = [];
  for (const token of tokens) {
    const word = splitWord(token);
    const previous = kept.at(-1);
    if (!isFiller(word)) kept.push(token);
    else if (previous !== undefined)
      kept[kept.length - 1] = withSentenceEnd(previous, word.trailing);
  }
  return kept;
};

export const removeFillers = (text: string) => mapLines(text, removeFromLine);
