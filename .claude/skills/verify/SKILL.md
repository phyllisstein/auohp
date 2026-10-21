---
name: verify
description: Launch and drive the AUOHP stack (Rust GraphQL API on Neo4j, plus the TanStack Start editor) in an isolated `auohp-verify` Docker Compose project, then prove a change works through the real user surfaces---GraphQL, the VTT captions endpoint, and the editor in a browser. Use whenever a change to apps/api, packages/core, apps/editor, docker-compose.yml, or scripts/ needs proof beyond unit tests.
---

# Verify AUOHP

Everything runs through `.claude/skills/verify/bin/verify` (call it from the repo root). It wraps `docker compose -p auohp-verify` with the root `docker-compose.yml` plus `compose.verify.yml`, which:

- swaps the app's `environment` secret for `verify.env`, so the API talks to the project-local Neo4j. The root `.env` points `NEO4J_URI` at a Neo4j Aura instance, and `scripts/watchman/develop.sh` sources the secret over any compose `environment:` value.
- detaches both containers from `nginx-proxy` and blanks their vhosts.
- publishes the API on `127.0.0.1:16060` and the editor on `127.0.0.1:13030`, and keeps Neo4j off host ports.
- mounts the git common dir read-only at its host path, so `git rev-parse HEAD` works in a worktree checkout (whose `.git` file names a host-absolute gitdir) and `apps/api/build.rs` stamps embedding Runs with the real commit.
- reuses the dev stack's `auohp_rust_target` and `auohp_cargo_registry` volumes, so launch skips a cold `cargo build`. `graph_data`, `jobs` (the API's SQLite job queue), and `node_modules` belong to the project and start empty.

Never drive the dev stack (`auohp-*` containers, `api.auohp.localhost`, `editor.auohp.localhost`) or Aura. Only one verification stack can run at a time because the ports are fixed. `verify up` refuses to start when `auohp-verify` already has containers.

## Launch

```bash
.claude/skills/verify/bin/verify up
```

What it does, in order:

1. Writes a run ID to `target/verify/.run-id` and creates `target/verify/<run-id>/`.
2. Runs `compose up -d --build`. Inside `app`, watchman's initial crawl fires `develop.sh api` (`download-models.py`, then `cargo run --package auohp-api`) and `develop.sh editor` (`pnpm run dev`).
3. Runs `develop.sh pnpm` explicitly, then restarts the editor with output in `/tmp/auohp-run/editor.log`. The `package-install` watchman trigger calls `develop.sh yarn`, which `develop.sh` doesn't handle, so the trigger never installs a fresh `node_modules` volume.
4. Waits for `GET http://127.0.0.1:13030/` to return HTML (300s, override with `VERIFY_EDITOR_TIMEOUT`).
5. Waits for `GET http://127.0.0.1:16060/health` to return `ok` (2700s, override with `VERIFY_API_TIMEOUT`). The API binds its port only after Neo4j answers, both Statement indexes exist, and the embedding model loads. So `ok` means the API is usable, not just that the process is up. A warm `rust_target` takes about 1--2 minutes. A cold one can take tens of minutes.

Then load seed data. Most features need an interview:

```bash
.claude/skills/verify/bin/verify seed            # Moises Agosto (interview 3) from assets/current/003_moises_agosto.json
.claude/skills/verify/bin/verify seed assets/current/125_<name>.json
```

`seed` runs `scripts/seed-interview.py <transcript>` against `http://127.0.0.1:16060/graphql`, saves its output to `target/verify/<run-id>/seed-<transcript-stem>.txt`, reads the interview number from the response (`seedInterview.interview.number`), and waits until every Statement in that interview has an embedding (900s, override with `VERIFY_EMBED_TIMEOUT`). The mutation only queues the embedding work. The API's embed worker picks the task up within one 5s poll, and `verify jobs` shows its row.

The script fuzzy-matches the transcript filename stem against the `filename` field in `docs/interview-manifest.yaml` (ratio of at least 0.5) and skips files that don't match, so a skipped file prints `not found in the interview manifest` and `seed` fails on the missing payload. The transcript argument may also be a directory of `*.json`, in which case `seed` waits on every interview it created. `assets/` is untracked and local to this machine. If `assets/current/` is missing, report that `seed` can't run. Don't hand-build a transcript.

## Doctor

```bash
.claude/skills/verify/bin/verify doctor
```

Read-only. Prints the branch, HEAD, and dirty state of the bind-mounted tree, the run ID, and container states. It also checks that the API and editor answer, that port 16060 belongs to `auohp-verify`, that the API's log says `connected to Neo4j at bolt://neo4j:7687`, and the Interview and Statement counts (total and embedded). It ends with `doctor: healthy` or `doctor: NOT healthy` (exit 1). Run it before driving and whenever something looks off. If `api db:` says anything other than local, stop and run `verify down`.

Logs: `verify logs` shows the app container (watchman plus API output), `verify logs editor` shows the Vite log, `verify logs neo4j` shows the database. Add a line count as a second argument.

The app container bind-mounts the working tree, so it always runs your current checkout, uncommitted edits included. Watchman restarts the API when `*.rs`, `Cargo.toml`, `Cargo.lock`, or `.env` change under `apps/api` or `packages/core`, and restarts the editor when `.env`, `tsconfig.json`, or `vite.config.ts` change under `apps/editor`. After an edit, wait for `/health` again before driving. Vite hot-reloads other editor files.

`verify restart` restarts the API without an edit. It runs `develop.sh api` in the container, the same path the watchman trigger takes, and waits for `/health` (2700s, override with `VERIFY_API_TIMEOUT`). `develop.sh` sends SIGTERM to the old API's process group and waits up to 10s before escalating to SIGKILL. The API logs `received SIGTERM; draining HTTP connections`, then `HTTP server drained; exiting`, then `workers stopped`, or, when an embedding task was mid-Run, `abandoned in-flight embedding task; it resumes after restart` after a 0.5s wait. In that case the API exits without waiting for the embedder, so the stop fits docker's 3s window. A `Group <pgid> ignored SIGTERM after 10s; sending SIGKILL.` line means the shutdown hung. `docker compose stop app` takes the same path: the container's PID 1 traps SIGTERM and stops the API, then the editor.

## Drive

Pick the feature from `features/README.md` and follow its file. The harness surfaces:

- **GraphQL**: `verify gql '<query>' '<variables-json>'` POSTs to `http://127.0.0.1:16060/graphql` and pretty-prints the JSON response. The first argument can also be a path to a `.graphql` file. The schema is at `GET http://127.0.0.1:16060/graphql` (GraphiQL) and in `apps/editor/src/api/schema-env.d.ts`.
- **HTTP**: `curl -fsS http://127.0.0.1:16060/interview/<n>/vtt` for captions, and `curl -fsS http://127.0.0.1:13030/<path>` for editor SSR HTML.
- **Browser**: open `http://127.0.0.1:13030/` with the Chrome tools (`mcp__claude-in-chrome__*`) or `browser-use`. Prefer accessible roles and names, then visible text, over CSS selectors. The editor is a React Aria app, so roles and names are its stable handles.
- **Graph state**: `verify cypher '<read query>'` runs `cypher-shell` inside this project's `neo4j` container and prints plain rows. Use it to confirm side effects. Never use it to perform the action under test.
- **Job queue**: `verify jobs` reads the API's SQLite queue (`/var/lib/auohp/jobs.sqlite` on the project's `jobs` volume) from inside the app container. It prints every task in queue `embed-statements` with its status (`Pending`, `Queued`, `Running`, `Done`, `Failed`, `Killed`), attempts, the worker holding it, and its JSON payload, then every worker that has registered, with its last heartbeat. Each API boot registers a worker under a fresh name. A task whose worker died stays `Running` until a live worker sees the dead one miss two 5s heartbeats and puts it back to `Pending` with one more attempt. Its Run is the `:Run` whose `apalisTaskId` is the task's id.

## Evidence

```bash
dir=$(.claude/skills/verify/bin/verify evidence <feature-id>)   # creates target/verify/<run-id>/<feature-id>/
.claude/skills/verify/bin/verify gql '...' '...' | tee "$dir/response.json"
```

Proof standards:

- Drive the real user path: a GraphQL operation the editor or seed script would send, the VTT URL a player would load, a click in the editor. Never use a Cypher write or a test-only resolver as the action.
- Capture both the action and the resulting state: the request (query and variables, or the command) next to the response, and for the editor, the step before and the state after.
- Check side effects separately from what the response says. After a mutation, read the change back through a second view, either another GraphQL query or a `verify cypher` count.
- Mocks are off the table. The stack has no mock boundaries, and the embedding model and Neo4j are real.

`target/` is gitignored and in `.watchmanconfig` `ignore_dirs`, so evidence written there never triggers a restart. `cargo clean` deletes it, so copy anything you want to keep.

## Cleanup

```bash
.claude/skills/verify/bin/verify down
```

Runs `compose down -v --remove-orphans` for `auohp-verify` only. That removes its containers, network, `graph_data`, `jobs`, and `node_modules`, and leaves the external dev build caches and everything under `target/verify/` alone. Never `docker kill` by name or pattern, and never touch `auohp-*` or `nginx-proxy` containers. Run `down` after failed runs too, since a half-started project blocks the next `up`.

`down` doesn't undo `pnpm install` inside the container rewriting workspace-level `apps/*/node_modules` on the host bind mount. The dev container does the same thing. The links are relative, so host tooling keeps working.

## Helpers

`.claude/skills/verify/bin/verify <command>`:

| Command | Effect |
| --- | --- |
| `up` | Launch, install, and wait until both surfaces are usable. Starts a new run ID. |
| `doctor` | Read-only health and isolation check. Exit 1 if not healthy. |
| `restart` | Restart the API through `develop.sh api` (SIGTERM, graceful drain) and wait for `/health`. |
| `seed [transcript]` | Seed a transcript file or directory (default `assets/current/003_moises_agosto.json`) and wait for its embeddings. |
| `gql <query\|file> [vars-json]` | POST GraphQL and pretty-print the response. |
| `cypher <query>` | Read-only Cypher against the verify graph. |
| `jobs` | Show the job queue's tasks (status, attempts, lock holder, task id) and registered workers. |
| `evidence <feature-id>` | Create and print `target/verify/<run-id>/<feature-id>/`. |
| `logs [app\|editor\|neo4j] [lines]` | Tail service logs. |
| `down` | Tear down `auohp-verify`. Evidence survives. |
