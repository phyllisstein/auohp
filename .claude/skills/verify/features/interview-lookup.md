# Look up interviews

A client fetches one interview by its number or UID, or lists interviews, and reads the interviewee, the linked videos, and the ordered transcript of statements with their timings and speakers.

## Sub-features

- `interview-by-number` returns one interview for `interview(number:)`.
- `interview-by-uid` returns the same interview for `interview(uid:)`.
- `interview-missing-args` returns the GraphQL error `missing uid and number` when neither argument is given.
- `interview-not-found` returns a GraphQL error for an unknown number.
- `interview-list` returns up to five interviews, oldest first.
- `interview-transcript` returns the transcript UID and its statements, ordered by start time, each with a speaker.

## How to get to it (user POV)

- POST `query { interview(number: N) { … } }` or `interview(uid: "…")` to `/graphql`. The editor's interview route will send this once the rewrite builds it.
- POST `query { interviews { … } }`.

## Driving it with bin/verify

Preconditions:

- Baseline: interview 3 is seeded.

- **By number.** Run `verify gql 'query { interview(number: 3) { uid number date interviewee { name } videos { uri } } }'`. `data.interview` has `number: 3`, `date: "2002-12-14"`, and `interviewee.name: "Moises Agosto"`. Keep `uid` for the next step.
- **By UID.** Run `verify gql 'query($u: String) { interview(uid: $u) { number } }' '{"u": "<uid>"}'`. The result is `number: 3`.
- **Missing args.** Run `verify gql 'query { interview { uid } }'`. `errors[0].message` is `missing uid and number`, and `data` is `null`.
- **Not found.** Run `verify gql 'query { interview(number: 999) { uid } }'`. `errors` is non-empty and `data` is `null`.
- **List.** Run `verify gql 'query { interviews { number date interviewee { name } } }'`. The list contains `{number: 3, date: "2002-12-14", interviewee: {name: "Moises Agosto"}}`.
- **Transcript.** Run `verify gql 'query { interview(number: 3) { transcript { uid statements { uid startTime person { name } } } } }'`. Expect 621 statements in ascending `startTime`, each with a `person`. Today the connection closes with no response (`curl: (52) Empty reply from server`), so report `interview-transcript` as failing.
- **Proof.** Tee each response into `$(verify evidence interview-lookup)/<sub-feature>.json`. For the transcript failure, also save `verify logs app 20`, which shows the panic.

## Gotchas

- `Interview.transcript` matches `<-[:SAYS]-(person:Person)`, but seeding writes `SAYS` from `:Speaker` nodes and never links them to a `:Person` (see [seed-interview](./seed-interview.md)). The match returns zero rows, and the resolver panics at `apps/api/src/graphql/queries/interviews.rs` (`no transcript uid found`). The panic kills the request, not the server. `/health` stays `ok`.
- An empty reply means the resolver panicked, so read `verify logs app`. It isn't a network problem.
- The not-found error message is the driver's `No more rows available in the query result`. Assert that `errors` is present, not the wording.
- `interviews` is capped at five (`LIMIT 5`). It isn't paginated.
