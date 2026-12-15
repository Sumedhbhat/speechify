import type { Event, Message } from "./events.ts";

export interface Remembered {
  readonly seq: number;
  readonly status?: Event;
  readonly finished?: Event;
}

export const nothingRemembered: Remembered = { seq: 0 };

export const remember = (previous: Remembered, event: Event): Remembered => {
  const remembered = { ...previous, seq: previous.seq + 1 };
  switch (event._tag) {
    case "Heard":
    case "Cancelled":
      return remembered;
    case "Finished":
      return { ...remembered, finished: event };
    case "Failed":
      return remembered.status?._tag === "Ready" ? remembered : { ...remembered, status: event };
    default:
      return { ...remembered, status: event };
  }
};

export const snapshot = ({ seq, status, finished }: Remembered): Message => ({
  _tag: "Snapshot",
  seq,
  events: [finished, status].filter((event) => event !== undefined),
});
