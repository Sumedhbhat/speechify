import { getVersion } from "@tauri-apps/api/app"
import { useEffect, useState } from "react"
import { loadSettings, loadVocabulary, saveSettings, saveVocabulary } from "./library.ts"
import { History } from "./pages/History.tsx"
import { Settings } from "./pages/Settings.tsx"
import { Status } from "./pages/Status.tsx"
import { Updates } from "./pages/Updates.tsx"
import { Words } from "./pages/Words.tsx"
import { useSaved } from "./useSaved.ts"
import { useStatus } from "./useStatus.ts"

const pages = ["Status", "History", "Words", "Settings"] as const
type Page = (typeof pages)[number]

const useVersion = () => {
  const [version, setVersion] = useState<string>()
  useEffect(() => {
    void getVersion().then(setVersion, () => undefined)
  }, [])
  return version
}

export const App = () => {
  const { status, connected } = useStatus()
  const version = useVersion()
  const [page, setPage] = useState<Page>("Status")
  const settings = useSaved(loadSettings, saveSettings)
  const vocabulary = useSaved(loadVocabulary, saveVocabulary)

  return (
    <main className="app" data-phase={status.phase} data-connected={connected}>
      <nav aria-label="Pages">
        {pages.map((name) => (
          <button
            key={name}
            type="button"
            aria-current={page === name ? "page" : undefined}
            onClick={() => setPage(name)}
          >
            {name}
          </button>
        ))}
      </nav>
      {page === "Status" && (
        <Status
          status={status}
          dictationKey={settings.value?.key ?? "RightShift"}
          handsFree={settings.value?.handsFree ?? false}
        />
      )}
      {page === "History" && <History key={status.finished} />}
      {page === "Words" && <Words saved={vocabulary} />}
      {page === "Settings" && <Settings saved={settings} />}
      {version && settings.value && (
        <Updates
          key={settings.value.channel ?? "installed"}
          visible={page === "Settings"}
          version={version}
          preference={settings.value.channel}
          choose={(channel) => settings.update((current) => ({ ...current, channel }))}
          dictating={status.phase === "listening" || status.phase === "polishing"}
        />
      )}
      {version && <footer className="version">Speechify {version}</footer>}
    </main>
  )
}
