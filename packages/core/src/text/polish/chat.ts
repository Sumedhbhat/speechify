import { Context, Effect, Layer, Schema } from "effect";
import { PlatformError } from "../../errors.ts";

export const ModelServer = Schema.Struct({ url: Schema.String, model: Schema.String });
export type ModelServer = typeof ModelServer.Type;

export class Chat extends Context.Service<
  Chat,
  {
    readonly ask: (
      server: ModelServer,
      system: string,
      user: string,
    ) => Effect.Effect<string, PlatformError>;
    readonly warm: (server: ModelServer) => Effect.Effect<void, PlatformError>;
  }
>()("@speechify/core/Chat") {
  static unavailable = Layer.succeed(Chat, {
    ask: () => Effect.fail(new PlatformError({ message: "no language model is set up" })),
    warm: () => Effect.void,
  });
}
