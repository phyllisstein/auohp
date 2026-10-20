# AUOHP verification map

This directory is the maintained list of what to verify in AUOHP's user-facing behavior. Read this index before driving the stack, then use the matching feature file as the recipe. Every command is `.claude/skills/verify/bin/verify <sub>` run from the repo root, written below as `verify <sub>`.

## Baseline preconditions

- `verify up` has completed on this run, and `verify doctor` prints `doctor: healthy`, including `api db: bolt://neo4j:7687 (local)`.
- `verify seed` has loaded interview 3 (Moises Agosto, `assets/current/003_moises_agosto.json`): 621 statements, all embedded.
- Never drive an instance that this run didn't start: not the dev stack, not `*.auohp.localhost`, not Aura.

## Driving conventions

- Start every recipe from the baseline unless its preconditions say otherwise.
- API: `verify gql '<query>' '<vars>'` for GraphQL, `curl` on `http://127.0.0.1:16060` for REST.
- Editor: a browser on `http://127.0.0.1:13030`. Locate elements by role and accessible name, then by visible text. Never locate by CSS, and never by the `data-tsd-source` attributes the devtools plugin injects.
- Confirm side effects with a read-only `verify cypher` or a second GraphQL query. Never perform the action under test through Cypher.
- After a mutation, reseed with `verify down && verify up && verify seed` instead of hand-reverting rows.

## Proof and skip reporting

- Save the request next to the response under `$(verify evidence <feature-id>)`.
- Browser proof is a screenshot plus an accessibility snapshot, taken before and after the action.
- Mutation proof includes a read-only second view of the stored value.
- Record the feature ID and the entry point you used with every artifact.
- A journey that fails because a precondition is missing (see each file's Gotchas) gets reported as failing, with the unmet precondition. Never reported as verified some other way.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph describing the user-visible behavior, followed by exactly four H2 sections, in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with bin/verify`, `Gotchas`. Keep implementation detail out unless it changes how a run should be driven or read.

## Features

- [Seed an interview](./seed-interview.md) covers ingesting a transcript through `seedInterview`, plus its background embedding pass.
- [Look up interviews](./interview-lookup.md) covers `interview(number|uid)`, `interviews`, and the transcript, interviewee, and video fields on an interview.
- [Captions](./captions.md) covers the WebVTT endpoint a player loads and `captions.spanAtTime`.
- [Search](./search.md) covers full-text `search.statementText` and semantic `search.interviews`.
- [Editor shell](./editor-shell.md) covers the editor's SSR document, its not-found route, and the devtools dock.

Not mapped: `createStatement`, `editStatement`, `destroyStatement`, and `addAsset` are wired into `MutationRoot`, but they're slated for removal and no client sends them. Add them here if that changes.
