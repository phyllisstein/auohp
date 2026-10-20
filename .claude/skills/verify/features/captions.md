# Captions

A video player loads an interview's captions as a WebVTT file, one cue per statement, keyed by the statement UID. A client can also ask which statement is on screen at a given playback time.

## Sub-features

- `captions-vtt` serves `text/vtt` with one cue per statement, ordered by start time.
- `captions-vtt-unknown` serves an empty `WEBVTT` document for an interview with no statements.
- `captions-span-hit` returns the statement whose span contains the given timestamp.
- `captions-span-miss` returns `null` for a timestamp outside every span.

## How to get to it (user POV)

- A player's `<track src>` pointing at `GET /interview/<number>/vtt`.
- POST `query { captions(interviewNumber: N) { spanAtTime(timestamp: T) { … } } }` to `/graphql`. The editor's playhead sync will send this.

## Driving it with bin/verify

Preconditions:

- Baseline: interview 3 is seeded.

- **Load VTT.** Run `curl -fsS -D "$d/vtt.headers" http://127.0.0.1:16060/interview/3/vtt -o "$d/3.vtt"`, with `d=$(verify evidence captions)`. `vtt.headers` contains `content-type: text/vtt`. `3.vtt` starts with `WEBVTT`, its first cue is a UID line followed by `00:01:04.480 --> 00:01:18.939`, and `grep -c -- '-->' "$d/3.vtt"` prints `621`.
- **Unknown interview.** Run `curl -s -o "$d/999.vtt" -w '%{http_code}' http://127.0.0.1:16060/interview/999/vtt`. The status is `200` and the body is only `WEBVTT`.
- **Span hit.** Run `verify gql 'query($t: Float!) { captions(interviewNumber: 3) { spanAtTime(timestamp: $t) { uid text startTime endTime } } }' '{"t": 70}'`. The result has `startTime: 64.48`, `endTime: 78.94`, and text beginning `Wait, he's having a problem.`
- **Cross-check.** The span-hit `uid` equals the first cue's UID line, and its `startTime` and `endTime` match that cue, so the two views agree.
- **Span miss.** Run the same query with `'{"t": 60}'`, which is before the first cue. `spanAtTime` is `null` and there's no `errors` key.
- **Proof.** Write each GraphQL query and its variables to `$d/span-hit.request` and `$d/span-miss.request`, and tee the responses into `$d/span-hit.json` and `$d/span-miss.json`, next to `3.vtt`, `999.vtt`, and `vtt.headers`.

## Gotchas

- Statement UIDs are generated per seed (they differ on every `verify up`), so compare the two views to each other, never to a remembered UID.
- An unknown interview number isn't a 404. It's a valid, empty VTT. Assert the cue count, not the status.
- VTT end times are written 1ms early (`78.94` → `00:01:18.939`) so contiguous cues don't overlap. Compare against the GraphQL span with that in mind.
- `spanAtTime` returns `person: null` on today's seeds, because no `:Speaker` is linked to a `:Person` (see [seed-interview](./seed-interview.md)). Don't assert a speaker here.
- `timestamp` is a `Float!` in seconds, not milliseconds.
