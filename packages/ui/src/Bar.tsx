import { useEffect } from "react";
import { hideBar, showBar } from "./barWindow.ts";
import { useStatus } from "./useStatus.ts";

const visibleCharacters = 60;

const tail = (text: string, count: number) => (count <= 0 ? "" : text.slice(-count));

const useBarWindow = (dictating: boolean) => {
  useEffect(() => {
    const change = dictating ? showBar() : hideBar();
    change.catch((cause: unknown) => console.warn("speechify: the bar could not move", cause));
  }, [dictating]);
};

export const Bar = () => {
  const { status, connected } = useStatus();
  const live = status.live;
  useBarWindow(live !== undefined);
  const tentative = tail(live?.tentative ?? "", visibleCharacters);
  const committed = tail(live?.committed ?? "", visibleCharacters - tentative.length);

  return (
    <main className="bar" data-connected={connected} aria-label="Dictation bar">
      <span className="dot" aria-hidden="true" />
      <p className="bar-text" aria-label="Live text">
        {committed}
        <span className="tentative">{tentative}</span>
      </p>
    </main>
  );
};
