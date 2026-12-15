import { execFile } from "node:child_process"
import { Paste, PlatformError } from "@speechify/core"
import { Effect, Layer } from "effect"
import { uIOhook, UiohookKey } from "uiohook-napi"

type Clipboard = { readonly read: [string, string[]]; readonly write: [string, string[]] }

const clipboards: Record<string, Clipboard> = {
  darwin: { read: ["pbpaste", []], write: ["pbcopy", []] },
  win32: {
    read: ["powershell", ["-NoProfile", "-Command", "Get-Clipboard -Raw"]],
    write: ["powershell", ["-NoProfile", "-Command", "Set-Clipboard -Value ([Console]::In.ReadToEnd())"]]
  },
  wayland: { read: ["wl-paste", ["--no-newline"]], write: ["wl-copy", []] },
  x11: { read: ["xclip", ["-selection", "clipboard", "-o"]], write: ["xclip", ["-selection", "clipboard"]] }
}

const clipboard =
  process.platform !== "linux" ? clipboards[process.platform] : process.env.WAYLAND_DISPLAY ? clipboards.wayland : clipboards.x11

const modifier = process.platform === "darwin" ? UiohookKey.Meta : UiohookKey.Ctrl

const run = ([file, args]: [string, string[]], input?: string) =>
  Effect.callback<string, PlatformError>((resume) => {
    const child = execFile(file, args, (cause, stdout) =>
      resume(cause ? Effect.fail(new PlatformError({ cause })) : Effect.succeed(stdout))
    )
    child.stdin?.end(input ?? "")
  })

export const PasteLive = Layer.succeed(Paste, {
  paste: (text: string) =>
    Effect.gen(function* () {
      if (!clipboard) return yield* new PlatformError({ cause: `no clipboard for ${process.platform}` })
      const previous = yield* run(clipboard.read).pipe(Effect.option)
      yield* run(clipboard.write, text)
      yield* Effect.sleep("50 millis")
      yield* Effect.sync(() => uIOhook.keyTap(UiohookKey.V, [modifier]))
      yield* Effect.sleep("250 millis")
      if (previous._tag === "Some") yield* run(clipboard.write, previous.value)
    })
})
