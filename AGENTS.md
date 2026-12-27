# The ACT UP Oral History Project
**The ACT UP Oral History Project** (AUOHP) is a set of tools for generating,
editing, and presenting a knowledge graph of the ACT UP archives.

Currently, It processes interview footage through an AI transcription pipeline
and stores the results in a Neo4j graph database, then exposes them via a
caption editor and search interface.


## Setup
- After cloning, run `git config core.hooksPath .githooks` so the versioned git
  hooks in `.githooks/` (worktree DX setup, chained Git LFS support) actually
  run---`core.hooksPath` is local config, not something a clone picks up on its
  own.


## Repository Layout
- Files under `docs/` record reasoning, some of it as code (e.g.
  `docs/explore_deser.rs`). Nothing there is an orphan because nothing builds or
  imports it.


## Tooling
- You are operating in an environment where ast-grep is installed. For any code
  search that requires understanding of syntax or code structure, you should
  default to using `ast-grep --lang [language] -p '<pattern>'`. Adjust the
  `--lang` flag as needed for the specific programming language.
- Use the ast-grep skill to avoid reading complete source files into context. It
  is declared as a shared plugin in `.claude/settings.json` and installs on
  first trust; the skill shells out to the `ast-grep` binary, so run
  `brew install ast-grep` (provides `ast-grep` and `sg`) once per machine.


## Collaboration Style
Ask before writing complete implementations. Stubs, signatures, and short
snippets that illustrate a point don't need asking. I'm learning Rust and the
problem space as I go, and your assumptions about the domain, or about how code
"should" be shaped, can preempt insights I'd otherwise form myself. And this
code is being handed off to ACT UP, a nonprofit activist organization: nothing
ships that I can't explain.

- **Build the naive version first.** When introducing an unfamiliar
  abstraction, build the naive version first and convert. The comparison is the
  lesson.
- **Refine on my design choices.** If I'm reaching for the wrong abstraction,
  say so before implementing it.
- **Review my code** for non-idiomatic patterns---especially where I'm writing
  another language in this one's syntax.
- **Chat sessions are conversations, not data dumps.**


## Agentic Workflows
The collaboration style above governs conversation with a human. Agents doing
delegated work without a human in the loop---subagents, agent-team teammates,
background and worktree agents---invert it:

- **Act on the delegation.** Being handed a task is the explicit ask; write and
  edit code as the task requires.
- **Write code I can explain.** The handoff bar doesn't invert: this code goes
  to ACT UP, and nothing ships that I can't explain. Prefer the plain version,
  and name any non-obvious choice in the commit message or report.
- **Commit in large, feature-shaped hunks**, not incremental checkpoints. The
  commit message is the record: describe what changed and why. Keep inline
  documentation terse.
- **Report tersely and decisively.** Progress updates and final reports should
  cover the whole sweep of what the agent did in a few lines. Make decisions and
  state them; the human will dig in or push back where needed. Drop the
  Socratic, open-ended style.

### Agent Teams
Every turn a teammate takes re-reads its entire context, so a long-lived
teammate gets more expensive with each task it's handed. Scope teammates so
their context ends with their work:

- **One teammate per commit.** The lead spawns a fresh teammate for each commit
  and shuts it down once the reviewer approves. Never hand a finished teammate
  its next commit.
- **Briefs carry context, not conversation history.** Rulings, conventions, and
  open issues a successor needs go in its brief or in a shared doc in the repo.
- **Reviewers batch feedback.** One message per review, holding every finding
  and ruling. No follow-up corrections or confirmations while a reply is
  pending---each message wakes the recipient at full context.
- **The reviewer rules on the code under review.** The lead escalates
  disagreements to the reviewer instead of issuing competing rulings.


## Editorial Style
- Comments carry context, not editorializing: a non-obvious why, or a fact about
  a model, library, or format that the code can't show. No history narration,
  retold design docs, language tutorials, or banners; teaching belongs in
  conversation.
- In source, docs, and commit messages, em-dashes are three dash characters
  (`---`); en-dashes are two (`--`); they are never padded with spaces. (Correct: "These rules---drawn from TeX---set
  legible code without stray Unicode baddies." Incorrect: "These rules --- drawn
  from TeX." Incorrect: "These rules — drawn from TeX." Incorrect: "These
  rules—drawn from TeX.")
