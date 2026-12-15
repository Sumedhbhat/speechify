const preambles = [
  "sure",
  "certainly",
  "of course",
  "absolutely",
  "here's",
  "here is",
  "here are",
  "i'd be happy",
  "i can help",
  "i'm sorry",
  "i cannot",
  "i can't",
  "as an ai",
  "okay, here",
];
const fillers = new Set(["um", "umm", "uh", "uhh", "uhm", "erm", "hmm"]);
const negations = new Set([
  "not",
  "no",
  "never",
  "nor",
  "without",
  "don't",
  "doesn't",
  "didn't",
  "can't",
  "cannot",
  "won't",
  "isn't",
  "aren't",
  "wasn't",
  "weren't",
  "shouldn't",
]);
const counting = new Set([
  "first",
  "second",
  "third",
  "fourth",
  "one",
  "two",
  "three",
  "four",
  "bullet",
]);
const labels = ["cleaned text:", "cleaned up text:", "corrected text:", "output:", "result:"];
const kept = 0.5;
const enoughWordsToMeasure = 4;
const newWordsAllowed = 2;
const newWordsShare = 5;

const wordsOf = (text: string) =>
  text
    .split(/\s+/u)
    .map((word) =>
      word
        .replaceAll("’", "'")
        .replace(/^[^\p{L}\p{N}']+|[^\p{L}\p{N}']+$/gu, "")
        .toLowerCase(),
    )
    .filter((word) => word !== "");

const withoutThinking = (answer: string) => {
  const end = answer.indexOf("</think>");
  const start = answer.indexOf("<think>");
  const tail =
    end !== -1 && (start === -1 || end < start) ? answer.slice(end + "</think>".length) : answer;
  return tail.replace(/<think>[\s\S]*?(<\/think>|$)/g, "");
};

const unwrap = (answer: string) => {
  let text = withoutThinking(answer)
    .replaceAll("<transcript>", "")
    .replaceAll("</transcript>", "")
    .trim();
  for (const label of labels)
    if (text.toLowerCase().startsWith(label)) text = text.slice(label.length).trim();
  if (text.startsWith("```")) {
    const fenced = text.slice(3);
    const newline = fenced.indexOf("\n");
    text = (newline === -1 ? fenced : fenced.slice(newline + 1))
      .trimEnd()
      .replace(/`+$/, "")
      .trim();
  }
  const quoted =
    (text.startsWith('"') && text.endsWith('"')) || (text.startsWith("“") && text.endsWith("”"));
  if (quoted && text.length >= 2 && (text.match(/["“”]/g) ?? []).length === 2)
    text = text.slice(1, -1).trim();
  return text;
};

const opensWithPreamble = (text: string) => {
  const lower = text.toLowerCase().replaceAll("’", "'");
  return preambles.some(
    (preamble) => lower.startsWith(preamble) && !/[\p{L}\p{N}]/u.test(lower[preamble.length] ?? ""),
  );
};

const listMarker = /^\s*(?:[-*•]\s|\d+[.)]\s)/u;

const hasList = (text: string) => text.split("\n").some((line) => listMarker.test(line));

const content = (text: string) =>
  wordsOf(text).filter((word) => [...word].length > 2 && !fillers.has(word));

const share = (of: ReadonlyArray<string>, within: ReadonlyArray<string>) =>
  of.length === 0 ? 1 : of.filter((word) => within.includes(word)).length / of.length;

const numbersOf = (text: string): ReadonlyArray<string> =>
  text
    .split("\n")
    .map((line) => line.replace(/^\s*\d+[.)]\s/u, ""))
    .join("\n")
    .match(/\d+/g) ?? [];

const countOf = (text: string, set: ReadonlySet<string>) =>
  wordsOf(text).filter((word) => set.has(word)).length;

const knownWords = (spellings: ReadonlyArray<string>) => spellings.flatMap(wordsOf);

const onlyFillers = (raw: string, spellings: ReadonlyArray<string>) => {
  const known = new Set(spellings.flatMap((spelling) => spelling.split(/\s+/u)));
  return raw.split(/\s+/u).every((token) => {
    const bare = token.replace(/^[^\p{L}\p{N}]+|[^\p{L}\p{N}]+$/gu, "");
    return bare === "" || (fillers.has(bare.toLowerCase()) && !known.has(bare));
  });
};

const reasonsFor = (raw: string, text: string, spellings: ReadonlyArray<string>) => {
  const [heard, written] = [content(raw), content(text)];
  const newWords = written.filter((word) => !heard.includes(word)).length;
  const heardWords = wordsOf(raw);
  const known = knownWords(spellings);
  const newName = text
    .split(/\s+/u)
    .filter((word) => /\p{Lu}/u.test(word))
    .flatMap(wordsOf)
    .some((word) => !heardWords.includes(word) && !known.includes(word));
  const heardNumbers = numbersOf(raw);
  const checks: ReadonlyArray<readonly [boolean, string]> = [
    [text === "", "was empty"],
    [opensWithPreamble(text) && !opensWithPreamble(raw), "talked back instead of cleaning up"],
    [
      hasList(text) && !hasList(raw) && heardWords.filter((word) => counting.has(word)).length < 2,
      "made a list nobody spoke",
    ],
    [
      wordsOf(text).length > Math.floor((heardWords.length * 3) / 2) + 8 ||
        newWords > Math.max(newWordsAllowed, Math.floor(written.length / newWordsShare)),
      "added words that weren't said",
    ],
    [
      heard.length >= enoughWordsToMeasure && share(heard, written) < kept,
      "left out too much of what was said",
    ],
    [countOf(raw, negations) !== countOf(text, negations), 'changed a "not"'],
    [numbersOf(text).some((number) => !heardNumbers.includes(number)), "changed a number"],
    [newName, "brought in a name that wasn't said"],
    [
      raw.trimEnd().endsWith("?") && !text.includes("?"),
      "answered the question instead of writing it",
    ],
  ];
  return checks.find(([failed]) => failed)?.[1];
};

export type Vetted = { readonly text: string } | { readonly reason: string };

export const vet = (raw: string, answer: string, spellings: ReadonlyArray<string>): Vetted => {
  const text = unwrap(answer);
  if (text.replace(/\.+$/, "").toLowerCase() === "empty") {
    return onlyFillers(raw, spellings) ? { text: "" } : { reason: "dropped everything" };
  }
  const reason = reasonsFor(raw, text, spellings);
  return reason === undefined ? { text } : { reason };
};
