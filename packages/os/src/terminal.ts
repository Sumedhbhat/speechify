import { type Event, Feedback, type StreamText } from "@speechify/core"
import { Effect, Layer } from "effect"

const line = ({ committed, tentative }: StreamText) => {
  const width = process.stdout.columns ?? 80
  const visible = committed.length + tentative.length
  return visible < width ? `${committed}\x1b[2m${tentative}\x1b[0m` : `…${(committed + tentative).slice(-(width - 2))}`
}

const show = (event: Event) => {
  switch (event._tag) {
    case "Ready":
      return console.log("Hold Right Shift and speak. Ctrl+C to quit.")
    case "Heard":
      return process.stdout.write(`\r\x1b[2K${line(event.text)}`)
    case "Finished":
      return console.log(`\r\x1b[2K${event.text}`)
    case "Failed":
      return console.error(`\r\x1b[2Kspeechify:`, event.error)
  }
}

export const TerminalLive = Layer.succeed(Feedback, { report: (event: Event) => Effect.sync(() => show(event)) })
