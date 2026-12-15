export interface Word {
  readonly leading: string;
  readonly core: string;
  readonly trailing: string;
}

const wordPattern = /^([^\p{L}\p{N}]*)(.*?)([^\p{L}\p{N}]*)$/u;

export const splitWord = (token: string): Word => {
  const [, leading = "", core = "", trailing = ""] = wordPattern.exec(token) ?? [];
  return { leading, core, trailing };
};

export const isPlainWord = ({ core }: Word) => core !== "" && /^[\p{L}'’]+$/u.test(core);

export const endsWeakly = ({ trailing }: Word) => /^[,;:]*$/.test(trailing);

export const endsWithPunctuationOnly = ({ trailing }: Word) => /^[,;:.!?]*$/.test(trailing);

export const endsSentence = (punctuation: string) => /[.!?]/.test(punctuation);

export const mapLines = (text: string, line: (tokens: ReadonlyArray<string>) => Array<string>) =>
  text
    .split("\n")
    .map((each) => line(each.split(/\s+/).filter((token) => token !== "")).join(" "))
    .join("\n");
