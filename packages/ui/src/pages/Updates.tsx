import { useState } from "react"
import type { Channel } from "../bindings/Channel.ts"
import type { Release } from "../bindings/Release.ts"
import { describe } from "../bridge.ts"
import { channels, downloadUpdate, installedChannel, installUpdate, loadReleases } from "../updates.ts"

interface Props {
  readonly version: string
  readonly preference: Channel | undefined
  readonly choose: (channel: Channel) => Promise<boolean>
  readonly visible: boolean
  readonly dictating: boolean
}

export const Updates = ({ version, preference, choose, visible, dictating }: Props) => {
  const installed = installedChannel(version)
  const channel = preference ?? installed
  const [busy, setBusy] = useState<string>()
  const [error, setError] = useState<string>()
  const [items, setItems] = useState<ReadonlyArray<Release>>()
  const [next, setNext] = useState<number | null>(null)
  const [downloaded, setDownloaded] = useState<string>()
  const [selected, setSelected] = useState<string>()

  if (!visible) return null

  const reset = () => {
    setSelected(undefined)
    setError(undefined)
    setItems(undefined)
    setNext(null)
  }

  const switchTo = (value: Channel) => {
    reset()
    void choose(value)
  }

  const check = async (page: number) => {
    if (page === 1) reset()
    setError(undefined)
    setBusy("Checking GitHub…")
    try {
      const result = await loadReleases(channel, page)
      setItems((previous) => [
        ...(previous ?? []),
        ...result.releases.filter((release) => !previous?.some((old) => old.version === release.version))
      ])
      setNext(result.next)
    } catch (cause) {
      setError(`Could not check for updates. ${describe(cause)}`)
    } finally {
      setBusy(undefined)
    }
  }

  const ready = selected !== undefined && downloaded === selected

  const proceed = async () => {
    if (!selected || (ready && dictating)) return
    const step = ready ? "install" : "download"
    setError(undefined)
    setBusy(`${ready ? "Installing" : "Downloading"} ${selected}…`)
    try {
      setDownloaded(undefined)
      await (ready ? installUpdate : downloadUpdate)(selected)
      if (ready) setBusy("Restarting…")
      else {
        setDownloaded(selected)
        setBusy(undefined)
      }
    } catch (cause) {
      setError(`Could not ${step} ${selected}. ${describe(cause)}`)
      setBusy(undefined)
    }
  }

  return (
    <section className="page updates" aria-label="Updates">
      <h2>Updates</h2>
      <small>Installed {version} ({installed})</small>
      <div className="update-controls">
        <label className="choice">
          <strong>Update channel</strong>
          <select disabled={!!busy} value={channel} onChange={(event) => switchTo(event.target.value as Channel)}>
            {channels.map((name) => <option key={name}>{name}</option>)}
          </select>
        </label>
        <button type="button" disabled={!!busy} onClick={() => void check(1)}>
          {channel === "Preview" ? "Browse previews" : "Check for updates"}
        </button>
      </div>
      {items?.length === 0 && <small>No signed {channel.toLowerCase()} releases are available yet.</small>}
      {items && items.length > 0 && (
        <div className="releases" role="radiogroup" aria-label="Available releases">
          {items.map((item) => (
            <label className="switch" key={item.version}>
              <input
                type="radio"
                name="release"
                disabled={!!busy || version === item.version}
                checked={selected === item.version}
                onChange={() => {
                  setSelected(item.version)
                  setError(undefined)
                }}
              />
              <span>
                {item.branch && <strong>{item.branch}</strong>}
                {item.version}
                {version === item.version && " (installed)"}
                <small>
                  <time dateTime={item.date}>{item.date.slice(0, 10)}</time>
                </small>
              </span>
            </label>
          ))}
        </div>
      )}
      {next !== null && (
        <button type="button" disabled={!!busy} onClick={() => void check(next)}>
          Load older previews
        </button>
      )}
      {selected && !busy && (
        <>
          {ready && (
            <small>
              {dictating
                ? "Finish dictating before installing."
                : `This replaces ${version} with ${selected} and restarts the app.`}
            </small>
          )}
          <button type="button" disabled={ready && dictating} onClick={() => void proceed()}>
            {ready ? `Install ${selected} and restart` : `Download ${selected}`}
          </button>
        </>
      )}
      {busy && <small role="status">{busy}</small>}
      {error && <p className="error" role="alert">{error}</p>}
    </section>
  )
}
