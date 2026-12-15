import type { Key } from "./bindings/Key.ts"

export const keyNames: Record<Key, string> = {
  RightShift: "Right Shift",
  RightAlt: "Right Alt",
  RightControl: "Right Ctrl"
}

export const keys = Object.keys(keyNames) as ReadonlyArray<Key>
