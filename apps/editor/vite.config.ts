import { defineConfig, type Plugin } from "vite";
import { devtools } from "@tanstack/devtools-vite";
import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import viteReact from "@vitejs/plugin-react";
import macros from "unplugin-parcel-macros";
import scssFunctions from "./src/styles/functions/index.ts";

// The macro plugin only matches ids ending in a source extension, so it skips
// the `?tsr-split=` modules TanStack Router makes from route files.
function styleMacros (): Plugin {
    const plugin = macros.vite() as Plugin;
    const transform = plugin.transform;
    if (typeof transform !== "function") {
        throw new Error("unplugin-parcel-macros no longer exposes transform as a function");
    }

    return {
        ...plugin,
        transform (code, id, options) {
            return transform.call(this, code, id.replace(/\?tsr-split=.*$/, ""), options);
        },
    };
}

const config = defineConfig({
    plugins: [
        styleMacros(),
        devtools(),
        tanstackStart({
            router: {
                routeFileIgnorePattern: `(\\.styles\\.(ts|tsx)$)|(__generated__)`,
                quoteStyle: "double",
                semicolons: true,
            },
            vite: {
                installDevServerMiddleware: true,
            },
        }),
        viteReact(),
    ],
    css: {
        preprocessorOptions: {
            scss: {
                functions: scssFunctions,
            },
        },
        modules: {
            localsConvention: "camelCaseOnly",
            generateScopedName: "[name]__[local]___[hash:base64:5]",
        },
    },
    build: {
        target: ["es2022"],
        // Lightning CSS produces a much smaller CSS bundle than the default minifier.
        cssMinify: "lightningcss",
        rollupOptions: {
            output: {
                // Bundle all S2 and style-macro generated CSS into a single bundle instead of code splitting.
                // Because atomic CSS has so much overlap between components, loading all CSS up front results in
                // smaller bundles instead of producing duplication between pages.
                manualChunks (id) {
                    if (/macro-(.*)\.css$/.test(id) || /@react-spectrum\/s2\/.*\.css$/.test(id)) {
                        return "s2-styles";
                    }
                },
            },
        },
    },
    optimizeDeps: {
        // The dependency scan runs before macros are expanded, and S2 only exports `./style` to Node.
        exclude: ["@react-spectrum/s2/style"],
    },
    ssr: {
        noExternal: ["@react-spectrum/s2"],
    },
});

export default config;
