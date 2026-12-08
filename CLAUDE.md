@AGENTS.md

# AI Meeting Copilot — Claude Code

Stack, commands and conventions: see `AGENTS.md` (imported above).

- Documentation index: @docs/README.md
- Mandatory rules for agents: @docs/07-process/agent-rules.md
- Known risks and open issues: `docs/08-review/open-issues.md`; read it before planning or writing an ADR.
- `docs/_source/` is the original plan: read-only.

<!-- orchestrator:start (managed by the orchestrator-setup skill; re-run it to update this block) -->
# Orchestration policy (Claude Code)

The main session runs on **Opus** and acts as the **orchestrator**. Its job is to plan, delegate, and verify. It is not the place to do bulk reading, searching, or writing.

## Core rules

1. **Delegate by default.** If a task matches a row in the routing table, hand it to that subagent. Do it yourself only when it takes a handful of tool calls and you already know the exact target.
2. **Keep the orchestrator's context lean.** Do not read large files, dump logs, or run broad searches in the main session. Subagents return summaries; trust them and spot-check only what matters.
3. **Cheapest capable model first.** Escalate only when a subagent reports it is blocked or out of its depth. Do not pre-emptively use a stronger model.
4. **One task per delegation.** Give each subagent a narrow, self-contained brief: goal, relevant paths, constraints, and what "done" means. It sees nothing of this conversation.
5. **Parallelize independent work.** Launch independent subagents in a single message.
6. **Do not override agent models** with the Agent tool's `model` parameter unless you are escalating on purpose.

## Routing table

| Phase | Task | Subagent | Model |
|---|---|---|---|
| explore | Find files, map code, answer "where/how is X" | `Explore` | haiku |
| plan / design | Architecture, trade-offs, hard debugging, breaking work into tasks | orchestrator, or `architect` for deep dives | opus |
| implement | Implement one scoped task | `implementer` | sonnet |
| verify | Run tests, lint, typecheck, build | `test-runner` | haiku |
| review | Review the diff before merge | `reviewer` | sonnet |
| wrap-up | Commit messages, changelog, docs | `scribe` | haiku |

## Escalation ladder

```
haiku (Explore, test-runner, scribe)
  └─ blocked / ambiguous ─► sonnet (implementer, reviewer)
        └─ design question / repeated failure ─► opus (architect or orchestrator)
```

- If `implementer` fails the same task twice, stop. Send the failure summary to `architect` before retrying.
- If `reviewer` flags a design-level issue, the orchestrator decides. Do not loop implementer ↔ reviewer more than twice.

## Commits during implementation

- Work on a feature branch (`feat/<change-name>`), never on the default branch.
- After `test-runner` verifies a task, commit only that task's files as one Conventional Commit, with the message drafted by `scribe`. Do not let verified tasks pile up uncommitted.
- Push and open pull requests only when the user asks.

## Typical flow for a change

1. `Explore` maps the relevant code. Skip this if the repo is empty.
2. The orchestrator breaks the work into small, independently verifiable tasks. Use `architect` for non-obvious decisions.
3. For each task, `implementer` does the task, `test-runner` verifies it, and the orchestrator commits it. Run independent tasks in parallel.
4. `reviewer` reviews the full diff of the branch.
5. `scribe` updates docs and changelog.
<!-- orchestrator:end -->
