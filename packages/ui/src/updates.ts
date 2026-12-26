import { invoke } from "@tauri-apps/api/core"
import type { Channel } from "./bindings/Channel.ts"
import type { Releases } from "./bindings/Releases.ts"

export const channels: ReadonlyArray<Channel> = ["Stable", "Nightly", "Preview"]

export const installedChannel = (version: string): Channel =>
  version.includes("-preview.") ? "Preview" : version.includes("-nightly.") ? "Nightly" : "Stable"

export const loadReleases = (channel: Channel, page: number) => invoke<Releases>("releases", { channel, page })

export const downloadUpdate = (version: string) => invoke<void>("download_update", { version })

export const installUpdate = (version: string) => invoke<void>("install_update", { version })
