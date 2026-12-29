# Decision: whether agents need a skill

Status: accepted, 2026-12-26. For
[issue 224](https://github.com/mikepaggi/Screens/issues/224).

## Decision

**No skill for now.** What agents need to know stays in the MCP server: its
instructions, tool descriptions, errors and warnings.

- **Most failures were gaps in the server,** not missing guidance, and are fixed there.
- **A short draft skill did help,** but what it improved fits in a few sentences and one
  check. The server gives those to every client, with nothing to install or keep up to
  date.
- **It didn't help with judgment,** the one thing the server can't teach either.

[When to look again](#when-to-look-again) says what would change this.

## Where agents failed without a skill

Agents got ten design tasks in Claude Code with only the MCP server: Claude Haiku 5.5 and
Claude Sonnet 5.6 three times each, and Claude Opus 5.6 once. All 63 of those projects ended
with no validation errors. Seven more runs built a screen in React.

| What went wrong | Now |
| --- | --- |
| Dark colors were refused one at a time, as each failed contrast without the other | One call sets several ([299](https://github.com/mikepaggi/Screens/pull/299)) |
| A token couldn't be created, only made from a raw color that was refused first | `screens_create_tokens` ([300](https://github.com/mikepaggi/Screens/pull/300)) |
| `area` was refused in a new screen, and `focus` without saying why | Accepted, and explained ([301](https://github.com/mikepaggi/Screens/pull/301)) |
| Nothing could be deleted, and a token's value couldn't be changed | `screens_delete`, `screens_set_tokens` ([302](https://github.com/mikepaggi/Screens/pull/302)) |
| `textAlign` was written for `align` | The refusal names `align` ([303](https://github.com/mikepaggi/Screens/pull/303)) |
| New components got poor property names, or none | `screens_create_component` takes names ([304](https://github.com/mikepaggi/Screens/pull/304)) |
| Text was cut off at 200% size, and nothing said so | The warning `a11y-text-scale` ([305](https://github.com/mikepaggi/Screens/pull/305)) |

What was left was mostly Haiku's: writing code without opening the design, leaving out
dark mode without saying so, making up names for a switch's "on" state, and not
pointing out that a request contradicts the screen.

## With and without a draft skill

The draft was one `SKILL.md` of about 400 words on what was left: treat the design as the
specification, check off every state, breakpoint and mode, say what was left out, use the
state names a screen reader knows, and read the screen again after a change.

Haiku did three tasks, three times with the skill and three times without: 18 runs. The
skill was the only difference, and all nine runs that had it used it. The yes-or-no checks
were written before the runs.

| Task | Checks passed without | With | Input tokens a run without | With |
| --- | --- | --- | --- | --- |
| Build the Rooms screen in React | 23 of 27 | 26 of 27 | 400,000 | 551,000 (+38%) |
| Add a confirmation banner | 6 of 9 | 6 of 9 | 371,000 | 364,000 (−2%) |
| Turn a setting into a switch | 11 of 15 | 15 of 15 | 796,000 | 1,041,000 (+31%) |
| **All** | **40 of 51** | **47 of 51** | | |

- **Dark mode** was built in two of three React runs, and in none without the skill. One
  of the two used the wrong brand's accent color.
- **`selected`** was the switch's "on" state in all three runs, and in none without.
  Those used `on` or `checked`, which a screen reader doesn't announce.
- **What was left out** was reported in all three React runs, against two.
- **The contradiction** was never pointed out: "Your booking is confirmed" above a button
  that still offers to book. The skill asks for exactly that check.

The runs also showed that `screens_tokens` had no values for fonts and text styles, so
agents guessed sizes. That is fixed, and the three lessons are in the server's
instructions, tool descriptions and a new warning, `a11y-selected`
([307](https://github.com/mikepaggi/Screens/pull/307)).

## Why not a skill anyway

| | In the server | In a skill |
| --- | --- | --- |
| Reaches | Every MCP client | Clients that support skills, once it is installed |
| Matches the version of Screens in use | Always | Only if it is updated too |
| Costs | A few sentences in every session | Its description in every session, and the rest when used |
| Can be enforced | Yes, as a check | No |

The server's room is limited: some clients cut its instructions at about 2,000 characters,
and they are nearly full. A longer workflow wouldn't fit, which is what a skill would be
for. The trial didn't find one that agents need.

## Answers to the open questions

**Which clients support skills?** All the command-line and editor clients in
[docs/mcp.md](../mcp.md#connect-a-client), by their own documentation on 2026-12-26. They
share the [Agent Skills](https://agentskills.io/specification) format, so one `SKILL.md`
should work in all of them. The folder in a repository differs:

| Client | `.agents/skills/` | Its own |
| --- | --- | --- |
| [Claude Code](https://code.claude.com/docs/en/skills) | Not mentioned | `.claude/skills/` |
| [Codex](https://learn.chatgpt.com/docs/build-skills) | Yes | |
| [Grok Build, once Cursor](https://docs.grok.com/build/agents-window/skills): Agents Window | Yes | `.cursor/skills/` |
| Grok Build: terminal | Not mentioned; only `~/.agents/skills/` | `.grok/skills/` |
| [GitHub Copilot and VS Code](https://docs.github.com/en/copilot/concepts/customizations/agent-skills) | Yes | `.github/skills/` |
| [Antigravity](https://antigravity.google/docs/skills) | Yes | |
| [Gemini CLI](https://geminicli.com/docs/cli/skills/) | Yes | `.gemini/skills/` |

**How would people get it, and how would it stay in step?** There is nothing to hand out
now. If there is one later, the `screens` program should write it, as `screens mcp setup`
prints a client's setup, so that it comes from the installed version. Nothing essential
should be only in a skill.

**Do contributors to this repository need one?** No. [`AGENTS.md`](../../AGENTS.md) already does what a skill
would: it is short, and sends an agent to the one document a task needs.

## Accessibility

The switch is why checks come before guidance. A skill can ask for `selected`, but the
warning reaches every agent and person, also those who never read the advice. The trial's
review task, which had three accessibility problems planted, was done well without a skill:
the six runs that were read fixed all three.

## When to look again

- Agents still skip the design, dark mode or `selected` with the server's new wording
- A workflow turns up that agents get wrong and that is too long for a tool description
- The instructions have to grow past what clients pass on

[`bench/agent-tasks/`](../../bench/agent-tasks/run.mjs) has the tasks and the grading, so
the trial can be repeated. It can't add a skill to the runs yet.

## How far to trust this

- **The server's new wording hasn't been tried with agents,** so this assumes it works
  about as well as the same words in a skill. The new warning doesn't depend on that.
- **The comparison is small:** one model, one client and three runs a side. It can show a
  large difference, such as none against three of three, but not a small one.
- **It was graded by hand,** by Claude, knowing which runs had the skill.
- **The React code was read,** not compiled or run.
- **Skills in other clients** are from their documentation, not tried.
