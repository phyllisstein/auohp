# Search

A reader finds statements across the archive, either by the words they contain (full-text, optionally within one interview) or by what they mean (embedding similarity fused with full-text ranking). Each hit carries the statement and its interview.

## Sub-features

- `search-text` returns statements whose text matches a full-text fragment, with their interview.
- `search-text-scoped` restricts `search-text` to one interview by `interviewUid`.
- `search-text-empty` returns `[]` for an empty fragment.
- `search-meaning` returns statements ranked by semantic similarity to a query (`search.interviews`), with an optional `limit` (default 15).

## How to get to it (user POV)

- POST `query { search { statementText(fragment: "…", interviewUid: "…") { … } } }`. This is the editor's find-in-interview.
- POST `query { search { interviews(query: "…", limit: N) { … } } }`. This is the reader's archive search.

## Driving it with bin/verify

Preconditions:

- Baseline: interview 3 is seeded and fully embedded (`verify doctor` shows `621, 621`).

- **Text match.** Run `verify gql 'query($f: String!) { search { statementText(fragment: $f) { statement { uid text } interview { number } } } }' '{"f": "Moises Agosto"}'`. Two hits, both with `interview.number: 3`, one with text `Okay, my name is Moises Agosto. Today is December 14, 2003.`
- **Scoped match.** Repeat with `interviewUid` set to `interview(number: 3).uid` (see [interview-lookup](./interview-lookup.md)). The same two hits come back. With a UID that doesn't exist, the result is `[]`.
- **Empty fragment.** Run with `'{"f": ""}'`. The result is `statementText: []`.
- **Meaning match.** Run `verify gql 'query($q: String!) { search { interviews(query: $q, limit: 3) { statement { text } interview { number } } } }' '{"q": "Okay, my name is Moises Agosto. Today is December 14, 2003."}'`. At least one hit from interview 3. Today it returns `[]` with no errors, so report `search-meaning` as failing.
- **Proof.** Tee each response into `$(verify evidence search)/<sub-feature>.json`. For `search-meaning`, also save `verify cypher 'SHOW VECTOR INDEXES YIELD name, state, populationPercent'`, which shows `statementEmbedding` `ONLINE` `100.0`, so the empty result can't be blamed on the index.

## Gotchas

- `search-meaning` joins `<-[:SAYS]-(:Person)` in `wrrf-search.cypher`, but seeds write `SAYS` from unlinked `:Speaker` nodes (see [seed-interview](./seed-interview.md)). The join matches nothing, and the query returns `[]`, not an error. An empty list here proves nothing about ranking.
- `search-text` joins the interviewee through `INTERVIEWS`, not `SAYS`, so it works on today's seeds.
- `interviewUid` is spliced into the Cypher string rather than bound as a parameter. Pass only UIDs taken from the API, and treat a quote character in that argument as a known injection path, not as a search input to test.
- The full-text index is eventually consistent. Right after `verify seed`, give a zero-hit `search-text` one retry before you report it.
