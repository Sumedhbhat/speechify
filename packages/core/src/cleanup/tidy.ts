import { endsWithPunctuationOnly, isPlainWord, mapLines, splitWord } from "./words.ts";

const isStandalonePunctuation = (token: string) => /^[,.?!;:]+$/.test(token);

const capitaliseIfPlain = (token: string) => {
  const word = splitWord(token);
  const plain =
    word.leading === "" &&
    isPlainWord(word) &&
    endsWithPunctuationOnly(word) &&
    word.core === word.core.toLowerCase();
  if (!plain) return token;
  const [first = "", ...rest] = token;
  return first.toUpperCase() + rest.join("");
};

const tidyLine = (tokens: ReadonlyArray<string>) => {
  const kept: Array<string> = [];
  for (const token of tokens) {
    const previous = kept.at(-1);
    if (!isStandalonePunctuation(token)) kept.push(token);
    else if (previous !== undefined) kept[kept.length - 1] = previous + token;
    else if (/[.?!]/.test(token)) kept.push(token);
  }
  const [first, ...rest] = kept;
  return first === undefined ? kept : [capitaliseIfPlain(first), ...rest];
};

export const tidy = (text: string) => mapLines(text, tidyLine).trim();
