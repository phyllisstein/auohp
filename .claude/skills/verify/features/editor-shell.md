# Editor shell

The editor (TanStack Start, SSR) serves a full HTML document for every route, hydrates it, shows a not-found page for unknown paths, and docks the TanStack devtools in development. The rewrite has no product routes yet. Add a feature file per route as each one lands.

## Sub-features

- `shell-ssr` server-renders `/` as a complete document containing the index route's content.
- `shell-hydrate` hydrates without console errors.
- `shell-not-found` renders `Not found` with HTTP 404 for an unknown path.
- `shell-devtools` shows the TanStack devtools trigger at the bottom right, with Router, Query, and Navigation panels.

## How to get to it (user POV)

- Open `http://127.0.0.1:13030/` in a browser.
- Open any unknown path, for example `http://127.0.0.1:13030/no-such-route`.

## Driving it with bin/verify

Preconditions:

- `verify up` has completed, and `verify doctor` shows `editor: ok`.

- **SSR.** Run `curl -fsS http://127.0.0.1:13030/ -o "$d/index.html"`, with `d=$(verify evidence editor-shell)`. `index.html` contains `<html lang="en">` and the text `Welcome to TanStack Start`.
- **Hydrate.** Open `http://127.0.0.1:13030/` in the browser and wait for the heading `Welcome to TanStack Start` (role `heading`, level 1). Read the console. There are no errors and no hydration-mismatch warnings.
- **Not found.** Run `curl -s -o "$d/not-found.html" -w '%{http_code}' http://127.0.0.1:13030/no-such-route`. The status is `404` and the body contains `Not found`. Open the same URL in the browser, where the visible text is `Not found`.
- **Devtools.** On `/`, choose the TanStack devtools trigger at the bottom right. Panels named `Router`, `Query`, and `Navigation` are listed.
- **Proof.** Save a screenshot and an accessibility snapshot of `/` and of `/no-such-route` into `$d`, next to the two HTML files and the console output.

## Gotchas

- The heading is the scaffold's placeholder. When the rewrite replaces `src/routes/index.tsx`, update `shell-ssr` and `shell-hydrate` to the new heading, not to whatever happens to render.
- In development every element carries a `data-tsd-source` attribute, so match text and roles, not raw tags like `<h1>`.
- The verify editor reaches nothing on the API yet. Once it does, its browser-side API URL comes from `VITE_AUOHP_API_URI` (`apps/editor/.env`), which points at the dev vhost. Override it to `http://127.0.0.1:16060` for the verify project before you map any API-backed route.
- Vite hot-reloads `src/` edits. Only `.env`, `tsconfig.json`, and `vite.config.ts` changes restart the server.
