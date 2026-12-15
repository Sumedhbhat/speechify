export type { StreamText } from "transcribe-cpp"
export { run } from "./dictate.ts"
export {
  type Event,
  Feedback,
  type KeyEvent,
  Keys,
  Microphone,
  Paste,
  PlatformError,
  type Recording
} from "./platform.ts"
export { Recognizer, RecognizerError } from "./recognizer.ts"
