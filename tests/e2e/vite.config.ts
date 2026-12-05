import { resolve } from "node:path";
import babel from "@rolldown/plugin-babel";
import { defineConfig, mergeConfig } from "vite";
import ui from "../../packages/ui/vite.config.ts";

const root = resolve(import.meta.dirname, "../../packages/ui");

export default defineConfig(
  mergeConfig(ui, {
    root,
    server: { host: "127.0.0.1", port: 0 },
    plugins: [
      process.env.SPEECHIFY_E2E_COVERAGE === "1" &&
        babel({
          // Count source lines before Vite strips TypeScript syntax.
          include: /[/\\]packages[/\\]ui[/\\]src[/\\].*\.ts$/,
          plugins: [
            [
              "babel-plugin-istanbul",
              { nycrcPath: resolve(import.meta.dirname, "nyc.config.json") },
            ],
          ],
        }),
      {
        name: "speechify-test-ipc",
        transformIndexHtml: {
          order: "pre",
          handler(html: string) {
            return html.replace(
              /<script type="module" src="(\/src\/(?:main|bar)\.ts)"><\/script>/,
              (_, entry: string) => `<script type="module">
                import { mockIPC } from "@tauri-apps/api/mocks";
                import { emit } from "@tauri-apps/api/event";
                const delivered = [];
                window.speechifyTestReplyCount = (command, text) => delivered.filter(
                  ([name, input]) => name === command && (text === undefined || text === input),
                ).length;
                const delivery = new MessageChannel();
                delivery.port1.onmessage = ({ data }) => delivered.push(data);
                mockIPC(async (command, args) => {
                  const reply = await window.invokeSpeechifyTest(command, args);
                  // The application handles the IPC promise at the microtask checkpoint.
                  // Post to a separate browser task so tests can wait for that checkpoint.
                  delivery.port2.postMessage([command, args?.text]);
                  if ("error" in reply) throw reply.error;
                  return reply.value;
                }, { shouldMockEvents: true });
                window.emitSpeechifyTestEvent = emit;
                await import(${JSON.stringify(entry)});
              </script>`,
            );
          },
        },
      },
    ],
  }),
);
