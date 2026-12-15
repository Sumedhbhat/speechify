import { describe, type ModelFile, Models, PlatformError, type Progress } from "@speechify/core";
import { Effect, Layer } from "effect";
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync } from "node:fs";
import { mkdir, rename, rm } from "node:fs/promises";
import { join } from "node:path";

const readTimeout = "60 seconds";

const digestOf = (path: string) =>
  new Promise<string>((resolve, reject) => {
    const hash = createHash("sha256");
    createReadStream(path)
      .on("data", (chunk) => hash.update(chunk))
      .on("end", () => resolve(hash.digest("hex")))
      .on("error", reject);
  });

const attempt = <A>(what: string, run: () => Promise<A>) =>
  Effect.tryPromise({
    try: run,
    catch: (cause) => new PlatformError({ message: `${what}: ${describe(cause)}` }),
  });

const write = (file: ReturnType<typeof createWriteStream>, chunk: Uint8Array) =>
  new Promise<void>((resolve, reject) =>
    file.write(chunk, (error) => (error ? reject(error) : resolve())),
  );

const close = (file: ReturnType<typeof createWriteStream>) =>
  new Promise<void>((resolve, reject) =>
    file.end((error?: Error | null) => (error ? reject(error) : resolve())),
  );

const download = (model: ModelFile, partial: string, progress: Progress) =>
  Effect.gen(function* () {
    const response = yield* attempt(`downloading ${model.file}`, () => fetch(model.url));
    if (!response.ok || !response.body) {
      return yield* new PlatformError({
        message: `downloading ${model.file}: HTTP ${response.status}`,
      });
    }
    const total = Number(response.headers.get("content-length") ?? 0);
    const reader = response.body.getReader();
    const file = createWriteStream(partial);
    const hash = createHash("sha256");
    let received = 0;
    while (true) {
      const { done, value } = yield* attempt(`downloading ${model.file}`, () => reader.read()).pipe(
        Effect.timeoutOrElse({
          duration: readTimeout,
          orElse: () =>
            Effect.fail(
              new PlatformError({
                message: `downloading ${model.file}: the server stopped sending`,
              }),
            ),
        }),
      );
      if (done) break;
      hash.update(value);
      yield* attempt(`writing ${partial}`, () => write(file, value));
      received += value.length;
      yield* progress(received, total);
    }
    yield* attempt(`writing ${partial}`, () => close(file));
    return hash.digest("hex");
  });

const ensureIn = (dir: string) => (model: ModelFile, progress: Progress) =>
  Effect.gen(function* () {
    const target = join(dir, model.file);
    if (
      existsSync(target) &&
      (yield* attempt(`checking ${target}`, () => digestOf(target))) === model.sha256
    ) {
      return target;
    }
    yield* attempt(`creating ${dir}`, () => mkdir(dir, { recursive: true }));
    const partial = `${target}.${process.pid}.partial`;
    const digest = yield* download(model, partial, progress);
    if (digest !== model.sha256) {
      yield* attempt(`removing ${partial}`, () => rm(partial, { force: true }));
      return yield* new PlatformError({
        message: `${model.file} has sha256 ${digest}, expected ${model.sha256}`,
      });
    }
    yield* attempt(`saving ${target}`, () => rename(partial, target));
    return target;
  });

export const ModelsIn = (dir: string) => Layer.succeed(Models, { ensure: ensureIn(dir) });
