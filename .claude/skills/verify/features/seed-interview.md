# Seed an interview

An operator loads a transcription into the graph. They run the seed script with a transcript JSON (or a directory of them), which it matches to the interview manifest by filename, the API creates the Interview, its interviewee, the Transcript, and every Statement in one transaction, and a queued embedding task then writes an embedding onto each Statement.

## Sub-features

- `seed-create` creates the Interview, Person, Transcript, and Statements, and returns their counts and UIDs.
- `seed-embed` writes a 1024-dim embedding onto every Statement after the mutation returns.
- `seed-video` links a Vimeo video when `docs/vimeo-manifest.yaml` has a match.
- `seed-speakers` creates one `:Speaker {label}` per diarization label under the Transcript (`WITH_SPEAKER`), with `SAYS` to each of its statements. Unlabeled segments go to `SPEAKER_??`.
- `seed-speaker-mapping` resolves labels to people through the `speakers` input (label → name, role, uid). The mutation accepts this input but never reads it, so no `:Speaker` is ever linked to a `:Person`.

## How to get to it (user POV)

- Run `./scripts/seed-interview.py <transcript> --graphql-endpoint <api>/graphql` from the repo root.
- Or send a `seedInterview(input: SeedInterviewInput!)` mutation directly.

## Driving it with bin/verify

Preconditions:

- `verify up` has completed, and `verify doctor` shows `interviews: 0`.
- `assets/current/003_moises_agosto.json` exists.

- **Seed.** Run `verify seed assets/current/003_moises_agosto.json`. The output (also saved to `target/verify/<run-id>/seed-003_moises_agosto.txt`) contains `"statementCount": 621`, `"embeddingsQueued": true`, `"number": 3`, `"name": "Moises Agosto"`, and `"date": "2002-12-14"`. The command then prints `ready: embeddings for interview 3`.
- **Graph side effects.** Run `verify cypher 'MATCH (i:Interview {number: 3})-[:HAS_TRANSCRIPT]->(t:Transcript)-[:CONTAINS]->(s:Statement) RETURN count(DISTINCT t), count(s), count(s.embedding)'`. The result is `1, 621, 621`.
- **Interviewee link.** Run `verify cypher 'MATCH (p:Person)<-[:INTERVIEWS]-(:Interview {number: 3}) RETURN p.name'`. The result is `"Moises Agosto"`.
- **Speakers.** Run `verify cypher 'MATCH (:Interview {number: 3})-[:HAS_TRANSCRIPT]->(:Transcript)-[:WITH_SPEAKER]->(sp:Speaker)-[:SAYS]->(s:Statement) RETURN sp.label, count(s) ORDER BY sp.label'`. Expect `SPEAKER_00` 1, `SPEAKER_01` 32, `SPEAKER_02` 570, `SPEAKER_03` 12, and `SPEAKER_??` 6, for 621 in total. Those counts come from `jq '[.transcription.segments[].speaker] | group_by(.) | map({(.[0] // "null"): length}) | add'` on the transcript.
- **Speaker mapping.** Run `verify cypher 'MATCH (s:Statement)<-[:SAYS]-(x) RETURN labels(x), count(*)'`. With `seed-speaker-mapping` working, at least some speakers resolve to `:Person`. Today every row is `["Speaker"]`, so report `seed-speaker-mapping` as failing.
- **Proof.** Save `seed-003_moises_agosto.txt` and both Cypher outputs under `$(verify evidence seed-interview)`.

## Gotchas

- The script matches the transcript filename stem to the manifest by fuzzy ratio (at least 0.5). A stem too far from every manifest `filename` is skipped with `not found in the interview manifest`, and nothing is seeded.
- `embeddingsQueued: true` only means the task's row is committed to the job queue. Search over meaning isn't usable until `count(s.embedding)` equals `count(s)`. `verify seed` waits for that.
- The writer and the readers disagree on who says a statement. Seeding writes `(:Speaker)-[:SAYS]->`, while `Interview.transcript` and `search.interviews` match `<-[:SAYS]-(:Person)`. Until one side changes, both readers find nothing. See [interview-lookup](./interview-lookup.md) and [search](./search.md). Sending `speakers` from the script won't help, because the mutation ignores it.
- When probing who `SAYS` a statement, leave the start node unlabeled (`(x)-[:SAYS]->`). A labeled probe only confirms the label you assumed.
- `videos` stays `[]` when the Vimeo manifest has no fuzzy match. The script prints `No matching Vimeo video found` and continues.
- Seeding the same number twice isn't idempotent. Reset with `verify down && verify up` first.
