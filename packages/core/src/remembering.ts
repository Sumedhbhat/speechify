import { Effect } from "effect";
import type { Event } from "./events.ts";
import type { Library } from "./library.ts";
import type { Feedback } from "./platform.ts";

export const remembering = (
  library: Library["Service"],
  inner: Feedback["Service"],
): Feedback["Service"] => ({
  report: (event: Event) =>
    Effect.gen(function* () {
      yield* inner.report(event);
      if (event._tag !== "Finished" || event.text === "") return;
      yield* library.record(event.text).pipe(
        Effect.catch((error) =>
          inner.report({
            _tag: "Failed",
            message: `could not save the dictation: ${error.message}`,
          }),
        ),
      );
    }),
});
