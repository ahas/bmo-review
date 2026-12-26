import { extname } from "node:path";
import { fileURLToPath } from "node:url";

import tailwind from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { consoleBundle } from "bmo-ui/bundle/console-bundle.js";
import { layerComponent, libraryComponent, readWords, wordsAsset } from "bmo-ui/bundle/console-parts.js";
import autoImport from "unplugin-auto-import/vite";
import components from "unplugin-vue-components/vite";
import { defineConfig } from "vite";

import type { Options as AutoImportOptions } from "unplugin-auto-import/types";

// The served module's build (docs/api.md, 「The console face」; bmo-ui's docs/console-bundles.md, 「What a bundle is」
// and 「The layer a bundle is built on」): the screen built for the browser as one ECMAScript module with the chunks
// it loads, its stylesheet, its words and the layer it is built on, written to dist/, the folder the service reads.
// `bun run bundle` runs it.

// A path of the bundle's own project.
function own(path: string): string {
  return fileURLToPath(new URL(`../${path}`, import.meta.url));
}

// What Nuxt hands a page of the layer without an import, imported from the shared libraries by name.
const NAMED: AutoImportOptions["imports"] = ["vue", { "nuxt/app": ["useRoute", "useRouter"], "@nuxt/ui/composables/useToast": ["useToast"] }];

const WORDS = readWords(own("i18n"));

export default defineConfig({
  root: own(""),
  publicDir: false,
  // Nuxt UI's stylesheet reads the theme Nuxt writes when it prepares the project.
  resolve: { alias: { "#build": own(".nuxt") } },
  // The module runs in the browser alone.
  define: { "import.meta.client": "true", "import.meta.server": "false" },
  plugins: [
    // bmo-ui's bundle build: the libraries the console shares left as the package's own path of what is imported,
    // so the console resolves each to the copy its app runs, and the layer the bundle is built on written beside
    // the module.
    consoleBundle({ name: "code", words: WORDS }),
    vue(),
    tailwind(),
    autoImport({ imports: NAMED, dts: false }),
    components({ dirs: [own("app/components")], resolvers: [libraryComponent, layerComponent], dts: false }),
    wordsAsset(WORDS)
  ],
  build: {
    outDir: own("dist"),
    emptyOutDir: true,
    cssCodeSplit: false,
    lib: { entry: { review: own("bundle/entry.ts") }, formats: ["es"], cssFileName: "review" },
    rolldownOptions: {
      output: {
        entryFileNames: "[name].js",
        chunkFileNames: "chunks/[name]-[hash].js",
        assetFileNames: (asset) => (asset.names.some((name) => extname(name) === ".css") ? "review.css" : "assets/[name]-[hash][extname]")
      }
    }
  }
});
