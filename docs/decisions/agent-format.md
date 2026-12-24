# Decision: which format agents read and write

Status: accepted, 2026-12-22. Answers
[issue 65](https://github.com/mikepaggi/Screens/issues/65).

## Recommendation

**Keep JSON, on disk and in replies, and slim the replies.** Don't add TOON or
another format.

- **Files:** no change. They already leave out defaults, so a compact JSON
  shape would save 0 to 4%. Sections, exploration areas, translations and
  motion can go ahead in JSON.
- **Replies:** stop sending data twice, leave out `null`s and defaults, print
  without indentation, and let an agent ask for part of a screen. The first two
  halve `screens_inspect_screen`. Reading one card of a 200-layer screen instead
  of all of it saves 99%.
- **TOON:** it needs *more* tokens than minified JSON for our screens,
  components and tokens: 7 to 28% more in the tables below, and 8% more on the
  one screen we counted with Claude. It wins only on long flat lists.

What our replies contain costs far more than the syntax they are written in.

## The numbers

Tokens, counted with `o200k_base`. Claude counts are higher, but the order is
the same (see [How far to trust the counts](#how-far-to-trust-the-counts)).
"Today" is the text as stored or sent now, which is indented JSON. **Bold** is
the smallest in the row.

| | Today | Minified JSON | Compact JSON | YAML | JSON5 | TOON |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Files** | | | | | | |
| Screen, `home` (starter) | 1,290 | 767 | **744** | 874 | 1,107 | 886 |
| Screen, `settings` (starter) | 1,597 | 930 | **908** | 1,076 | 1,383 | 1,092 |
| Screen, 200 layers (bench) | 13,785 | **8,880** | **8,880** | 9,835 | 12,113 | 9,938 |
| Component, `button` | 473 | **288** | **288** | 316 | 413 | 309 |
| Tokens, `base.tokens.json` | 2,213 | 1,349 | **1,301** | 1,658 | 2,074 | 1,580 |
| **MCP replies** | | | | | | |
| `screens_project`, starter | 1,176 | 649 | **641** | 783 | 1,007 | 714 |
| `screens_get_screen`, `home` | 1,312 | 779 | **753** | 896 | 1,125 | 908 |
| `screens_get_screen`, 200 layers | 13,869 | **8,938** | **8,938** | 9,903 | 12,189 | 10,001 |
| `screens_inspect_screen`, `home` | 4,098 | 2,302 | **1,702** | 2,865 | 3,362 | 2,884 |
| `screens_inspect_screen`, `settings` | 7,781 | 4,270 | **2,903** | 5,442 | 6,323 | 5,472 |
| `screens_inspect_screen`, 200 layers | 66,978 | 38,992 | **27,847** | 48,384 | 55,249 | 46,893 |
| `screens_get_component`, `button` | 489 | **297** | **297** | 332 | 427 | 325 |
| `screens_tokens`, starter | 6,081 | 4,197 | **4,043** | 4,862 | 5,530 | 4,642 |
| `screens_a11y`, 200 layers | 4,925 | 3,002 | 2,263 | 3,553 | 4,468 | **2,105** |

- *Compact JSON* is minified, without `null`, empty values and layer defaults,
  with boxes and paddings as arrays and uniform lists as `{cols, rows}`.
- JSON5 here is indented. Minified, its unquoted keys save 2 to 11% over
  minified JSON on everything but `a11y`, too little to give up plain JSON for.
  JSONC without comments is JSON.
- Shorter keys don't help: abbreviating 25 common keys took `settings` from 930
  to 925 tokens, because common words are already one token.

### Changing what is sent

| Reply, minified JSON | Now | Changed | Saved |
| --- | ---: | ---: | ---: |
| `inspect`, `home`: no repeated data, no defaults | 2,302 | 943 | 59% |
| `inspect`, `settings`: the same | 4,270 | 2,062 | 52% |
| `inspect`, 200 layers: the same | 38,992 | 18,757 | 52% |
| `inspect`, 200 layers: the same, one card only | 38,992 | 369 | 99% |
| `tokens`: without `color` and `scopes` | 4,197 | 951 | 77% |

- `screens_inspect_screen` also returns the whole stored document
  (`screens_get_screen`) and the reading order (`screens_a11y`). Every layer
  carries fields such as `"stroke":null,"src":null,"component":null`.
- `screens_tokens` writes each color seven times, in four notations. Agents write
  token references, so they should rarely need more than the value. This cut does
  remove information, so it needs a way to ask for it.
- In TOON, the slimmed `inspect` replies are larger again: 1,170, 2,149 and
  22,579 tokens.

### What reaches the model

The server sends each reply twice: indented in `content`, and as
`structuredContent`. Clients choose which one the model sees.

- **Claude Code 2.1.353 passed on `structuredContent`, minified.** We called
  `screens_get_component` and saw what arrived. User reports agree
  ([55677](https://github.com/anthropics/claude-code/issues/55677),
  [79944](https://github.com/anthropics/claude-code/issues/79944)). There, the
  "Minified JSON" column is today's cost, and TOON in `content` would never be
  seen.
- **Clients that read `content` pay the "Today" column.** Minifying it saves
  them 31 to 49%. MCP says `content`
  [should hold the serialized JSON](https://modelcontextprotocol.io/specification/2026-07-28/server/tools#structured-content),
  so a different format there would also go against the specification.
- **The CLI prints indented JSON.** Minified, `inspect home` would drop from
  2,567 to 1,399 tokens and `tokens list --json` from 2,959 to 1,953.
- **Large replies may not arrive at all.** Claude Code saves a text result over
  50,000 characters [to a file](https://code.claude.com/docs/en/mcp#mcp-output-limits-and-warnings).
  Inspecting the 200-layer screen is 125,082 characters minified, and still
  55,751 when slimmed. Only reading part of a screen fixes that.

## Storage

Pretty JSON costs 55 to 72% more tokens than minified when an agent opens a file
directly. That is the price of the following, and it is worth paying: agents
using MCP don't pay it.

| | JSON (indented) | YAML | JSON5 / JSONC | TOON |
| --- | --- | --- | --- | --- |
| Schema validation | Works today, with the schemas in `spec/schema/` | After conversion | After conversion | After conversion |
| [DTCG tokens](https://www.designtokens.org/tr/2025.10/format/) | Required: token files "are JSON" | Not valid | Not valid | Not valid |
| Rust | `serde_json` | `serde_yaml` is [archived](https://github.com/dtolnay/serde-yaml); several forks | `json5` crate | `toon-format` 0.7 |
| Swift | Built in | Third-party package | Built in (`allowsJSON5`) | [`toon-swift`](https://github.com/toon-format/toon-swift) package |
| Git merges (below) | Correct | Correct | Not tested; same line layout | Conflicts |

Leaving JSON would split a project in two, since tokens have to stay JSON.

**Merges.** We made two edits to `settings` on separate branches and merged them
with `git merge-file`:

| Edits | Indented JSON | YAML | TOON | Minified JSON |
| --- | --- | --- | --- | --- |
| Two layers added at opposite ends of one list | Correct | Correct | **Conflict** | Conflict |
| Layers added in two frames | Correct | Correct | Correct | Conflict |
| One adds a layer, one edits another | Correct | Correct | Correct | Conflict |

TOON writes a list's length in its header (`children[5]`), so two people adding
layers to one list always touch the same line. Minified JSON is one line, so
everything conflicts.

**YAML has a trap the starter already hits.** The Notifications row has the
value `On`. A YAML 1.2 writer leaves it unquoted, and a YAML 1.1 reader turns it
into `true`.

## TOON today

- **Specification:** active, but still moving. It is
  [version 4.4, "Working Draft"](https://github.com/toon-format/spec). Its
  [changelog](https://github.com/toon-format/spec/blob/main/CHANGELOG.md) lists
  breaking versions 2.0 and 3.0 in November 2025 and 4.0 in July 2026. Version 4
  output can be rejected or misread by version 3 readers, and stored version 3
  files may need re-encoding. That is a poor base for files meant to last.
- **Rust:** the official [`toon-format`](https://crates.io/crates/toon-format)
  crate is at 0.7.0, says it follows 4.4, and had about 616,000 downloads in the
  last 90 days.
- **Adoption:** wide interest (about 25,700 GitHub stars), mostly for prompts.
  We didn't find a design tool that stores files in it.
- **Its own advice:** for deeply nested or non-uniform data,
  ["compact JSON often wins outright"](https://github.com/toon-format/toon#when-not-to-use-toon).
  A screen is exactly that.

## Accuracy

**We did not measure how accurately agents read or edit each format.** A fair
test needs many fresh, identical runs across models, and that needs paid model
calls. The recommendation doesn't assume that smaller means more accurate.

Published evidence, none of which tests editing an existing document:

| Source | Finding | Limits |
| --- | --- | --- |
| [TOON's benchmark](https://github.com/toon-format/toon#retrieval-accuracy) | Reading: TOON 72.2%, indented JSON 71.4%, YAML 70.1%, minified JSON 69.0%, each about ±2.9. On nested configuration: indented JSON 94.8%, YAML 93.1%, minified JSON and TOON 91.4% | By TOON's authors. The overall intervals overlap. The only Claude model is Haiku 4.5 |
| [Structured Context Engineering](https://arxiv.org/abs/2602.05447) | Across 9,649 runs and 11 models, Claude included, format had no significant effect (p = 0.484). Compact or unfamiliar formats could cost *more* tokens in use | SQL tasks. We read the abstract only |
| [Notation Matters](https://arxiv.org/abs/2605.29676) | In agent loops, TOON saved up to 18% of tokens, lost about 9 points of accuracy, and broke parallel tool calls for most models | Five open-weight setups, no Claude |
| [TOON vs JSON generation](https://arxiv.org/abs/2603.03306) | Plain JSON was the most accurate to write. On nested invoices TOON was right first time 0% of the time, JSON 90% | 21 models, no Claude; four prompts |

Overall: no reliable gain from TOON when reading, and a real risk when writing.
Minified JSON may read slightly worse than indented JSON (69.0% against 71.4%),
but those intervals overlap too, and Claude Code already gets it minified.

### An experiment to settle it

[`bench/agent-format/`](../../bench/agent-format/run.mjs) is ready to run
([issue 128](https://github.com/mikepaggi/Screens/issues/128)). **Only a pilot
has been run, so there is no accuracy result yet.** It can use the paid API, or
a claude.ai plan through Claude Code at no extra charge.

- **Formats:** indented JSON, minified JSON, slimmed JSON and TOON. Slimmed here
  is minified with a four-sided padding as `[top, right, bottom, left]`, since a
  stored screen already leaves out `null`s and defaults.
- **Screens:** `settings`, and a 200-layer screen. That one is like those from
  `screens bench`, but some cards differ. In the originals all cards are alike,
  so there is little to ask about them, and slimmed and minified JSON are the
  same text.
- **Reading:** 30 questions with one right answer, half on each screen, such as
  "which layers use `{color.text.secondary}` at `md`?"
- **Editing:** 20 requests, half on each screen, such as "add a row after
  Appearance". The model replaces pieces of the text with a tool, as agents
  change files. The result goes through `screens validate` and is then compared
  with the one right result, so an unrelated change counts as a failure. An edit
  that can't be applied, parsed or validated goes back with the error, for three
  attempts in all.
- **Runs:** five fresh runs each, 1,000 calls for each model before retries. The
  issue asks for two Claude models and one other. The script runs Claude models;
  the other still has to be chosen and connected.
- **Recorded:** right or wrong, right first time, attempts, tool calls, and
  tokens in and out. Refused, expired and failed calls are counted apart.
- **Intervals:** 95%, by resampling tasks and not calls, because five runs of one
  task are alike. Formats are compared on the same tasks.

**Rule, proposed before any result.** The baseline is minified JSON, which is
what Claude Code sees. All models count together, and a difference counts only
if its interval leaves out zero:

| If | Then |
| --- | --- |
| TOON is at least 5 points better at editing, and not worse at reading | Look at TOON for replies again |
| Indented JSON is at least 5 points better at either | Reconsider minifying replies |
| Slimmed JSON is at least 5 points worse at either | Don't shorten paddings |
| Anything else | The decision stands |

With 20 edits, a real difference of a few points can stay hidden. "Anything
else" then means "no large difference found", not "no difference".

```sh
npm install --prefix /tmp/agent-format @toon-format/toon@4.4.0 \
  gpt-tokenizer@4.1.2 @anthropic-ai/sdk@1.25.0
cargo build --release -p screens-cli
MODULES=/tmp/agent-format node --test bench/agent-format/test.mjs     # free
node bench/agent-format/run.mjs plan --modules /tmp/agent-format      # free
node bench/agent-format/run.mjs run --modules /tmp/agent-format \
  --out /tmp/agent-format-results --budget 100                        # paid
node bench/agent-format/run.mjs run --modules /tmp/agent-format \
  --out /tmp/agent-format-plan --plan --model claude-haiku-5-5        # uses your plan
```

`plan` prints what a run would cost. `run` uses message batches, at half the
usual price, and doesn't send a batch that could take the total past the budget.
It saves every reply, so it can stop and go on, and print the report again
without paying twice.

With `--plan`, the calls go through `claude -p`, and only if it is signed in with
a claude.ai plan. They count toward the plan's limits. If usage credits are on,
calls past the limit may be charged. Claude Code adds a little text of its own
to each call, asks for edits as structured output instead of a tool call, and
gets a retry as text. All formats are treated alike, but don't mix these results
with those from the API. A stopped run goes on where it was.

**Pilot, 2026-12-24.** Claude Haiku 5.5 did one question on the large screen and
one edit on `settings`, once in each format: 9 calls with one retry. All eight
came out right. Only TOON needed a second try: the model added layers to a list
without raising the count in its header, so the file could not be read. That is
one edit, too little to conclude anything. The calls would have cost about $0.02
at list prices. By that measure, one full run of 200 calls takes about $0.50 of
Haiku, $9 of Sonnet 5.6 or $18 of Opus 5.6.

## Trade-offs

- Leaving out `null`s and defaults means agents must know that absent means the
  default. The tool descriptions have to say so.
- Removing `document` and `readingOrder` from `inspect` can break agents that
  read them there. The Mac app uses the same command and needs both, so trim in
  the MCP server, not in the shared command.
- Minified CLI output is harder for people to read. Indent for a terminal and
  minify when piped, or add a flag.
- `{cols, rows}` lists save about a quarter on long flat lists, but agents would
  have to learn a shape of ours. Not worth it yet.

## Still unknown

- Agent accuracy on our files, above.
- What other clients (Cursor's desktop app, ChatGPT) pass to the model. Claude
  Code and Codex CLI 0.180.0 passed on `structuredContent`, and `grok` 2.0.25,
  from the makers of Cursor, passed on `content`, so both fields are needed.
  Copilot CLI 1.0.129 passed on both when they differed, and one when they were
  the same, as ours are. Antigravity CLI 1.6.1 and Gemini CLI 0.74.1 passed on
  `content`.
  Claude Code's behavior has changed between versions.
- Which `inspect` and `tokens` fields agents really use.
- Real projects. The bench screens repeat one card, so their text and structure
  vary less than real designs.

Look again if TOON reaches a stable release and the experiment favors it, or if
most replies become long flat lists.

## Method

Measured at commit `b45573c`, on the starter and on a project from
`screens bench --screens 20 --layers 200`, copied from its temporary folder
before the command deleted it. `screens_project` includes the project's path, so
its count changes by a few tokens with the folder.

[`bench/format-tokens.mjs`](../../bench/format-tokens.mjs) starts the MCP server,
takes each reply's `content` text, writes the same data in every format, checks
that TOON, YAML and JSON5 read back unchanged, and counts. It runs locally. The
top of the file lists the exact library versions.

```sh
npm install --prefix /tmp/format-tokens @toon-format/toon@4.4.0 yaml@2.9.1 \
  json5@2.2.3 gpt-tokenizer@4.1.2 @anthropic-ai/tokenizer@0.0.4
cargo build --release
node bench/format-tokens.mjs --modules /tmp/format-tokens --screen settings
```

"Changing what is sent", the short keys, the CLI figures and the merges came from
one-off scripts. To repeat the first, take the `inspect` reply, delete
`document` and `readingOrder`, then drop `null`, `{}`, `[]`, `opacity: 1`,
`radius: 0` and `clip: false`.

### How far to trust the counts

Anthropic doesn't publish a local tokenizer for current Claude models, and its
[counting endpoint](https://platform.claude.com/docs/en/build-with-claude/token-counting)
needs an API key. So we used three sources:

1. **`o200k_base`**, OpenAI's tokenizer, through `gpt-tokenizer`: the tables.
2. **`@anthropic-ai/tokenizer`**, Anthropic's old local tokenizer, which doesn't
   match current models. YAML and TOON come closer to minified JSON here (1 to
   10% larger), and still beat it only where TOON does above, on the long
   `a11y` list.
3. **Claude Opus 5.6 itself.** Claude Code records input tokens per turn, so we
   printed one sample per turn and read the increase, less about 7 tokens of
   overhead. One reading each:

| `screens_get_screen`, `settings` | `o200k_base` | Claude Opus 5.6 | Against minified |
| --- | ---: | ---: | ---: |
| Indented JSON | 1,605 | 2,310 | +58% |
| Minified JSON | 942 | 1,459 | |
| YAML | 1,098 | 1,549 | +6% |
| TOON | 1,115 | 1,573 | +8% |

Trust the order and the rough size of the gaps. For real Claude counts, multiply
the tables by 1.3 to 1.6. TOON's and YAML's penalty is smaller on Claude than
the tables suggest.
