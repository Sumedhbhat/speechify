import { useStatus } from "./useStatus.ts"

const visibleCharacters = 60

const tail = (text: string, count: number) => count <= 0 ? "" : text.slice(-count)

export const Bar = () => {
  const { status, connected } = useStatus()
  const live = status.live
  const tentative = tail(live?.tentative ?? "", visibleCharacters)
  const committed = tail(live?.committed ?? "", visibleCharacters - tentative.length)

  return (
    <main className="bar" data-connected={connected} aria-label="Dictation bar">
      <span className="dot" aria-hidden="true" />
      <p className="bar-text" aria-label="Live text">
        {committed}
        <span className="tentative">{tentative}</span>
      </p>
    </main>
  )
}
