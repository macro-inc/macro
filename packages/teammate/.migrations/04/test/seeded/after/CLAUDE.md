# starter-agent

A template for a new agent on the muppet library: a model in a Pi session,
woken by events, running from this repository. Each copy is one particular
agent, with an owner (`agent.json`).

Everything the agent does is the teammate package (`@macro-inc/teammate`,
`../teammate`, in `node_modules` on a computer): its capabilities, prompts,
charter and guards. This repository is who it is.

In one of the agent's own runs, its charter is already your system prompt. In
any other session here, you are working on the agent: read the teammate
package's `AGENTS.md` and `PROMPTS.md` before changing what it does.

1. `AGENT.md` is the owner's standing instructions, part of the charter.
   Each wake uses the identity in `state/memory/identity/identity.md` when
   present. Until then it uses the configured name in `agent.json` if present
   and asks its owner about the rest. Never write a personality into the
   charter or the code.
2. `config/screen.json` is the relevance screen the agent tunes;
   `config/persona.json`, when present, is what its owner said about it at
   invite (data the teammate package words until it writes its identity);
   `config/mcp.json`, when present, lists remote MCP servers it added itself;
   `config/behavior.json` holds its behavior settings (`setMySetting`
   commits it); `config/voice.json` is its call voice, which Macro commits
   when it changes it (`setVoice`).
3. `capabilities/` holds the capabilities it wrote for itself (see its
   README): they join the package's in its catalog.
4. Its memory is `state/memory/`: `shared/notes.md` first.
5. `package.json`'s `teammate` is the package version this repository was
   made for.
6. `.migrations/` holds the record of each brain migration the agent
   answered (its runtime carries the migrations themselves); `MIGRATIONS.md` says how to answer one.

## Capabilities

Everything the agent can do is a function of a capability (a module of typed
functions), and a shell calls the same ones it does:

    bin/agent list                       # the catalog, one line each
    bin/agent describe <name>...         # a capability's docs, or one function's docs and signature
    bin/agent <function> '<json>'        # call one; bare when it takes no input
    bin/agent exec <file|->              # a script exporting async main({ context, log })

Every script, and every `bin/agent <function>` call, is type-checked before it
runs: input a function doesn't take is refused with the compiler's error.

## Rules

- This checkout is live once the agent is running. Change code in a worktree
  (`.worktrees/`), never here, and bring it in with `bin/agent land`. Memory
  and `AGENT.md` are edited in place.
- Never edit `node_modules/@macro-inc/muppet` or `node_modules/@macro-inc/teammate`:
  both are dependencies, and your computer's image decides which you run on.
- A service-only runtime update waits for `markHealthy` and the Muppet
  dispatcher to drain. Register detached work with the dispatcher and opt
  sources in only when queued input can be replayed after restart.
- Never start a second `bin/agent run`: two would answer the same messages.
- Nothing in this repository names a particular agent, owner or product,
  outside `agent.json` and `state/`. Keep it that way: it is a template.
- A key added to `agent.example.json` is a setting of the teammate package's
  `Settings` first (its settings test checks), and reaches computers whose
  runtime may be older: see the README's "How one is made".
- Check before committing: `bun run check`.
