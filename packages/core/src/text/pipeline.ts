import { Context, Effect, Layer } from "effect";
import { removeFillers } from "./rules/fillers.ts";
import { collapseRepeats } from "./rules/repeats.ts";
import { tidy } from "./rules/tidy.ts";
import type { Term } from "./terms.ts";
import { vocabulary } from "./vocabulary.ts";

export type TextStage = (text: string) => Effect.Effect<string>;

export interface TextChoices {
  readonly cleanup: boolean;
  readonly terms: ReadonlyArray<Term>;
}

export const rule =
  (apply: (text: string) => string): TextStage =>
  (text) =>
    Effect.sync(() => apply(text));

export const ruleStages: ReadonlyArray<TextStage> = [
  rule(removeFillers),
  rule(collapseRepeats),
  rule(tidy),
];

const stagesFor = (rules: ReadonlyArray<TextStage>, { cleanup, terms }: TextChoices) => [
  ...(terms.length > 0 ? [rule(vocabulary(terms))] : []),
  ...(cleanup ? rules : []),
];

export class TextPipeline extends Context.Service<
  TextPipeline,
  {
    readonly clean: (text: string, choices: TextChoices) => Effect.Effect<string>;
  }
>()("@speechify/core/TextPipeline") {
  static from = (rules: ReadonlyArray<TextStage>) =>
    Layer.succeed(TextPipeline, {
      clean: (text, choices) =>
        Effect.reduce(
          stagesFor(rules, choices),
          () => text,
          (current, stage) => stage(current),
        ),
    });

  static rules = TextPipeline.from(ruleStages);
}
