import type { Settings } from "./library.ts";

const doubleTapMillis = 400;
const shortestPressMillis = 300;

export type Mode = "hold" | "untilNextTap";

export interface TriggerState {
  readonly holding?: { readonly pressedAt: number };
  readonly locked: boolean;
  readonly ignoreNextRelease: boolean;
  readonly lastTapAt?: number;
}

export const idle: TriggerState = { locked: false, ignoreNextRelease: false };

export type Action =
  | { readonly _tag: "Start"; readonly mode: Mode }
  | { readonly _tag: "Stop" }
  | { readonly _tag: "Nothing" };

const nothing: Action = { _tag: "Nothing" };

export const pressed = (
  state: TriggerState,
  settings: Settings,
  now: number,
): [TriggerState, Action] => {
  if (state.locked) return [{ ...state, locked: false, ignoreNextRelease: true }, { _tag: "Stop" }];
  if (state.holding) return [state, nothing];
  const secondTap =
    settings.handsFree && state.lastTapAt !== undefined && now - state.lastTapAt <= doubleTapMillis;
  if (secondTap)
    return [
      { locked: true, ignoreNextRelease: true },
      { _tag: "Start", mode: "untilNextTap" },
    ];
  return [
    { ...state, holding: { pressedAt: now } },
    { _tag: "Start", mode: "hold" },
  ];
};

export const released = (state: TriggerState, now: number): [TriggerState, Action] => {
  if (state.ignoreNextRelease) return [{ ...state, ignoreNextRelease: false }, nothing];
  if (!state.holding) return [state, nothing];
  const tapped = now - state.holding.pressedAt < shortestPressMillis;
  const next: TriggerState = tapped
    ? { locked: false, ignoreNextRelease: false, lastTapAt: now }
    : idle;
  return [next, { _tag: "Stop" }];
};

export { shortestPressMillis };
