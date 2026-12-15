import type { Event, Message } from "./events.ts";

export interface Remembered {
  readonly seq: number;
  readonly status?: Event;
  readonly live?: Event;
  readonly finished?: Event;
}

export const nothingRemembered: Remembered = { seq: 0 };

const afterDictation = ({ live: _live, ...rest }: Remembered): Remembered => rest;

export const remember = (previous: Remembered, event: Event): Remembered => {
  const remembered = { ...previous, seq: previous.seq + 1 };
  switch (event._tag) {
    case "Heard":
      return { ...remembered, live: event };
    case "Cancelled":
      return afterDictation(remembered);
    case "Finished":
      return { ...afterDictation(remembered), finished: event };
    case "Failed":
      return remembered.status?._tag === "Ready"
        ? afterDictation(remembered)
        : { ...remembered, status: event };
    default:
      return { ...remembered, status: event };
  }
};

export const snapshot = (id: string, { seq, status, live, finished }: Remembered): Message => ({
  _tag: "Snapshot",
  id,
  seq,
  events: [finished, status, live].filter((event) => event !== undefined),
});
