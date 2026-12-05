import { resolve } from "node:path";
import { defineConfig, mergeConfig } from "vite";
import ui from "../../packages/ui/vite.config.ts";

const root = resolve(import.meta.dirname, "../../packages/ui");

export default defineConfig(
  mergeConfig(ui, {
    root,
    server: { host: "127.0.0.1", port: 0 },
    plugins: [
      {
        name: "speechify-test-ipc",
        transformIndexHtml: {
          order: "pre",
          handler(html: string) {
            return html.replace(
              '<script type="module" src="/src/main.ts"></script>',
              `<script type="module">
                import { mockIPC } from "@tauri-apps/api/mocks";
                mockIPC(async (command, args) => {
                  const reply = await window.invokeSpeechifyTest(command, args);
                  if ("error" in reply) throw reply.error;
                  return reply.value;
                }, { shouldMockEvents: true });
                await import("/src/main.ts");
              </script>`,
            );
          },
        },
      },
    ],
  }),
);
