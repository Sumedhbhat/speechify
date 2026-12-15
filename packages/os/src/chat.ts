import { Chat, describe, type ModelServer, PlatformError } from "@speechify/core";
import { Effect, Layer } from "effect";

const timeoutMillis = 15_000;
const shownErrorCharacters = 200;
const loopbackHosts = new Set(["127.0.0.1", "localhost", "[::1]"]);

const base = (server: ModelServer) => server.url.trim().replace(/\/+$/, "");

const speaksOpenAi = (server: ModelServer) => base(server).endsWith("/v1");

const refusal = (server: ModelServer): string | undefined => {
  const url = URL.parse(base(server));
  if (url === null || !["http:", "https:"].includes(url.protocol)) {
    return `the language model address "${base(server)}" needs http:// or https://`;
  }
  return url.protocol === "http:" && !loopbackHosts.has(url.hostname)
    ? "a language model on another machine needs an https:// address, so dictations aren't sent in the clear"
    : undefined;
};

const request = async (server: ModelServer, path: string, body: unknown) => {
  const where = base(server);
  const response = await fetch(`${where}${path}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(timeoutMillis),
  }).catch((cause: unknown) => {
    throw new Error(`couldn't reach the language model at ${where}: ${describe(cause)}`);
  });
  const text = await response.text();
  if (!response.ok) {
    throw new Error(
      `the language model at ${where} answered ${response.status}: ${text.trim().slice(0, shownErrorCharacters)}`,
    );
  }
  try {
    return JSON.parse(text) as unknown;
  } catch {
    throw new Error(`the language model at ${where} didn't answer in JSON`);
  }
};

const post = (server: ModelServer, path: string, body: unknown) => {
  const refused = refusal(server);
  return refused === undefined
    ? Effect.tryPromise({
        try: () => request(server, path, body),
        catch: (cause) => new PlatformError({ message: describe(cause) }),
      })
    : Effect.fail(new PlatformError({ message: refused }));
};

interface Reply {
  readonly choices?: ReadonlyArray<{
    readonly message?: { readonly content?: unknown };
    readonly finish_reason?: unknown;
  }>;
  readonly message?: { readonly content?: unknown };
  readonly done_reason?: unknown;
}

const contentOf = (answer: unknown, openAi: boolean) => {
  const reply = (typeof answer === "object" && answer !== null ? answer : {}) as Reply;
  const first = Array.isArray(reply.choices) ? reply.choices[0] : undefined;
  const finish = openAi ? first?.finish_reason : reply.done_reason;
  if (finish === "length") {
    return Effect.fail(new PlatformError({ message: "the language model's answer was cut short" }));
  }
  const content = openAi ? first?.message?.content : reply.message?.content;
  return typeof content === "string"
    ? Effect.succeed(content)
    : Effect.fail(new PlatformError({ message: "the language model's answer had no text" }));
};

let warming = false;

export const ChatLive = Layer.succeed(Chat, {
  ask: (server, system, user) => {
    const messages = [
      { role: "system", content: system },
      { role: "user", content: user },
    ];
    const openAi = speaksOpenAi(server);
    const asked = openAi
      ? post(server, "/chat/completions", {
          model: server.model,
          messages,
          temperature: 0,
          stream: false,
        })
      : post(server, "/api/chat", {
          model: server.model,
          messages,
          stream: false,
          options: { temperature: 0 },
        });
    return asked.pipe(Effect.flatMap((answer) => contentOf(answer, openAi)));
  },
  warm: (server) =>
    Effect.suspend(() => {
      if (speaksOpenAi(server) || warming) return Effect.void;
      warming = true;
      return post(server, "/api/generate", { model: server.model }).pipe(
        Effect.asVoid,
        Effect.ensuring(
          Effect.sync(() => {
            warming = false;
          }),
        ),
      );
    }),
});
