import { spawn } from "node:child_process"
import { Microphone, PlatformError } from "@speechify/core"
import { Cause, Effect, Layer, Queue, Stream } from "effect"

const sampleRate = 16_000
const chunkBytes = (sampleRate / 1000) * 160 * 4

const command: Record<string, [string, string[]]> = {
  linux: ["arecord", ["-q", "-t", "raw", "-f", "FLOAT_LE", "-r", `${sampleRate}`, "-c", "1"]],
  darwin: ["ffmpeg", ["-loglevel", "error", "-f", "avfoundation", "-i", ":0", "-ac", "1", "-ar", `${sampleRate}`, "-f", "f32le", "-"]]
}

const toSamples = (bytes: Buffer) => {
  const copy = new Uint8Array(bytes.length - (bytes.length % 4))
  copy.set(bytes.subarray(0, copy.length))
  return new Float32Array(copy.buffer)
}

export const MicrophoneLive = Layer.succeed(Microphone, {
  open: Effect.gen(function* () {
    const entry = command[process.platform]
    if (!entry) return yield* new PlatformError({ cause: `no recorder for ${process.platform}` })
    const queue = yield* Queue.unbounded<Float32Array, PlatformError | Cause.Done>()
    const recorder = yield* Effect.acquireRelease(
      Effect.sync(() => spawn(entry[0], entry[1], { stdio: ["ignore", "pipe", "inherit"] })),
      (recorder) => Effect.sync(() => recorder.kill("SIGKILL"))
    )
    let pending = Buffer.alloc(0)
    recorder.stdout.on("data", (data: Buffer) => {
      pending = Buffer.concat([pending, data])
      if (pending.length < chunkBytes) return
      Queue.offerUnsafe(queue, toSamples(pending))
      pending = pending.subarray(pending.length - (pending.length % 4))
    })
    recorder.on("error", (cause) => Queue.failCauseUnsafe(queue, Cause.fail(new PlatformError({ cause }))))
    recorder.on("close", () => {
      if (pending.length >= 4) Queue.offerUnsafe(queue, toSamples(pending))
      Queue.endUnsafe(queue)
    })
    return {
      audio: Stream.fromQueue(queue),
      stop: Effect.sync(() => recorder.kill("SIGINT"))
    }
  })
})
