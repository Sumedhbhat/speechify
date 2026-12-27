import { type ChildProcess, spawn } from "node:child_process"
import { once } from "node:events"
import { createInterface } from "node:readline"
import { fileURLToPath } from "node:url"
import type { Entry } from "../../../packages/ui/src/bindings/Entry.ts"
import type { Settings } from "../../../packages/ui/src/bindings/Settings.ts"
import type { Term } from "../../../packages/ui/src/bindings/Term.ts"

export interface Seed {
  readonly settings?: Settings
  readonly vocabulary?: Array<Term>
  readonly history?: Array<Entry>
  readonly languageModel?: { readonly answer?: string; readonly held?: boolean }
  readonly keyboardFails?: string
  readonly download?: boolean
  readonly blocked?: Array<string>
  readonly installed?: string
  readonly releases?: {
    readonly pages?: Array<Array<unknown>>
    readonly latest?: unknown
    readonly latestFails?: boolean
    readonly installFails?: string
  }
}

const repository = fileURLToPath(new URL("../../..", import.meta.url))
const target = process.env.CARGO_TARGET_DIR ?? `${repository}/target`
const binary = `${target}/release/harness${process.platform === "win32" ? ".exe" : ""}`

const firstLine = async (child: ChildProcess) => {
  if (!child.stdout) throw new Error("the harness has no output")
  const lines = createInterface({ input: child.stdout })
  const exited = once(child, "exit").then(([code]) => {
    throw new Error(`the harness stopped with ${String(code)} before it was ready`)
  })
  const [line] = await Promise.race([once(lines, "line"), exited])
  return String(line)
}

export const startBackend = async (seed: Seed, folder: string) => {
  const child = spawn(binary, [folder, JSON.stringify(seed)], { stdio: ["ignore", "pipe", "inherit"] })
  const exited = once(child, "exit").then(([code, signal]) => ({ code, signal }))
  const url = await firstLine(child)
  const call = async (method: "GET" | "POST", path: string) => {
    const response = await fetch(`${url}${path}`, { method })
    const body: unknown = await response.json()
    if (!response.ok) throw new Error(`${method} ${path}: ${JSON.stringify(body)}`)
    return body
  }
  const saved = async (file: string): Promise<unknown> => {
    const text = await call("GET", `/saved/${file}`)
    return typeof text === "string" ? JSON.parse(text) : undefined
  }
  return {
    url,
    press: () => call("POST", "/press"),
    release: () => call("POST", "/release"),
    speak: (clip: string) => call("POST", `/speak/${clip}`),
    dictate: async (clip: string) => {
      await call("POST", "/press")
      await call("POST", `/speak/${clip}`)
      await call("POST", "/release")
    },
    letTheModelAnswer: () => call("POST", "/answer"),
    unplugMicrophone: () => call("POST", "/unplug"),
    finishDownload: () => call("POST", "/download"),
    pasted: () => call("GET", "/pasted") as Promise<Array<string>>,
    chats: () => call("GET", "/chats") as Promise<Array<unknown>>,
    releasePages: () => call("GET", "/releases") as Promise<Array<number | null>>,
    installs: () => call("GET", "/installs") as Promise<Array<string>>,
    savedSettings: () => saved("settings.json"),
    savedVocabulary: () => saved("vocabulary.json"),
    quit: async () => {
      if (child.exitCode === null && child.signalCode === null) await call("POST", "/quit").catch(() => child.kill())
      const { code, signal } = await exited
      if (code !== 0) throw new Error(`the harness stopped with ${String(code ?? signal)}`)
    }
  }
}

export type Backend = Awaited<ReturnType<typeof startBackend>>
