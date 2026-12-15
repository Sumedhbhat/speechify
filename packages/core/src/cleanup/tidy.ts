import { isPlainWord, mapLines, splitWord } from "./words.ts";

const isStandalonePunctuation = (token: string) => /^[,.?!;:]+$/.test(token);

const capitaliseIfPlain = (token: string) => {
  const word = splitWord(token);
  const plain = word.leading === "" && isPlainWord(word) && word.core === word.core.toLowerCase();
  return plain ? token.charAt(0).toUpperCase() + token.slice(1) : token;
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
