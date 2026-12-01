# Generative UI in agent chat

Status: implemented behind the `enable-generative-ui` flag. Date: 2026-12-01.

## 1. Problem

Agents in Macro answer in prose, with markdown tables and lists. Many answers are really a chart, a few key numbers, a table, a side-by-side comparison, a plan, or a question with a few obvious answers. Prose makes the user read numbers that a picture would show at once, and markdown tables break on a phone.

We want the agent to show those answers as native UI inside the conversation. The UI has to:

- look like the rest of Macro in light and dark themes, on desktop and phone;
- be safe (no model-written code running in the app);
- be cheap in tokens and latency;
- fail gracefully on any surface that cannot draw it.

The hardest requirement is that the numbers are true. A chart that looks right and shows invented values is worse than prose.

## 2. How others do it

Every major vendor now runs more than one tier. The three families, in the names LangChain and CopilotKit both use:

- **Controlled.** The model calls a tool with typed data, and the host renders a component it wrote.
- **Declarative.** The model composes a spec from a catalog of components, and the host renders it natively.
- **Open-ended.** The model, or a third-party server, writes HTML/JS that runs in a sandboxed iframe.

Some of the evidence below comes from system prompts that have leaked publicly (the `asgeirtj/system_prompts_leaks` collection). These are unofficial; they are marked "(leaked)".

**Claude (claude.ai).**
- *Native display tools* (leaked): `chart_display_v0`, `step_card_display_v0`, `ask_user_input_v0`, `comparison_card_display_v0` and others. The model sees a small typed JSON schema; the app renders first-party components.
  - The chart tool takes `style: line|bar|scatter`, `series[{name, values|points}]` and `x_axis`/`y_axis`. Its description says to prefer it over the Visualizer for plain charts because "it renders immediately, needs no code, and matches the app's design system".
  - Every card has a required `summary` ("One short sentence (under 15 words) … for surfaces that can't render it … Write this last") and a "don't use when" list: not for a single number, and not when the data would be invented.
- *Visualizer* (leaked tool, documented feature): `show_widget{title, loading_messages, widget_code}` takes raw SVG or an HTML fragment.
  - It streams into a sandboxed iframe as tokens arrive, and scripts run after streaming. A `read_me` call first loads a design guide. `sendPrompt(text)` posts a user message.
  - It is used only when the typed tools can't express the request.
- *Artifacts:* full pages on a separate origin per artifact (`*.claudeusercontent.com`) under a strict CSP.
- *MCP Apps:* third-party UIs in a double iframe (below).

**ChatGPT.**
- *`genui` catalog* (leaked): first-party widgets. The model finds them with `genui.search`, runs them with typed args (`genui.run({name: {args}})`), and places the result in its text with a `【genui|id】` marker.
- *`charts_widget_v2`* (leaked OpenAI skill): a JSON chart spec (`chartType`, `meta{title, description}`, `xKey`, `series[{dataKey, label, valueFormat}]`, with `data` last) for bar, line, pie and scatter. "Let the host renderer own the card, spacing, axes, grid, tooltip, legend, colors."
  - Its escape hatch is `app_block`: one HTML fragment with no external scripts, no network and no storage.
  - The help center lists the same four chart types as interactive; anything else becomes a static image.
- *Python charts:* matplotlib run in a sandbox. The prompt says never set colors or use subplots, so the host can restyle the result.
- *Canvas* was retired in May 2026 in favor of inline writing and code blocks.
- *Apps SDK:* now built on MCP Apps; `window.openai` is "legacy".
  - The model sees `content` and `structuredContent`; `_meta` goes only to the widget.
  - OpenAI advises splitting data tools from render tools, so the model checks the data before it renders.
  - Inline cards get at most two actions, no nested scrolling and no tabs.

**Vercel AI SDK.**
- The current pattern (v5 to v7): the model sees an ordinary tool, and the client renders a component per tool name by switching on the part's state: `input-streaming` → `input-available` → `output-available` | `output-error`.
- While args stream, the client parses partial JSON.
- `data-*` parts are updated in place by id.
- The older RSC `streamUI` is marked experimental. Its own migration guide lists the reasons: components remount on `.done()` and flicker, there can be quadratic data transfer, and streams can't be aborted.

**MCP-UI and MCP Apps.**
- MCP-UI embedded UI resources in tool results: raw HTML, an external URL, or remote-dom.
- MCP Apps (SEP-1865, stable 2026-01-26) replaced it, and ChatGPT, Claude and VS Code now implement it.
  - A tool's `_meta.ui.resourceUri` points to a pre-declared `ui://` HTML template.
  - The host renders the template in an iframe on a separate origin (a double iframe on the web), under a CSP the server declares. The default is `default-src 'none'` with no network access.
  - The iframe talks JSON-RPC over `postMessage`: `ui/message`, `tools/call` for app-only tools, and `ui/update-model-context`.
  - The host may stream `ui/notifications/tool-input-partial`, and the view "MUST NOT rely on partial arguments for critical operations".
  - The model never writes the UI; it only calls the tool.

**A2UI and json-render.**
- Both have the model compose from a catalog using a flat list of `{id, type, props, children: [ids]}` plus a data model bound by JSON Pointer, streamed one complete message or patch per line.
  - A2UI v1.0 sends `createSurface` / `updateComponents` / `updateDataModel` messages.
  - json-render sends RFC 6902 patches building `{root, elements, state}`.
- Rendering is native, with no code to run.
- A2UI found raw wire JSON about 3× longer than a positional DSL, with more errors on small models. Its default is now a compact DSL ("Express") that the server compiles to JSON.

**Chart spec formats.**
- *Vega-Lite* is the best-studied declarative target. In one benchmark it passed 84.5% of the time, and 96.1% with self-debugging. It costs about 283KB gzipped on the client, and its theming takes resolved colors, not CSS variables.
- *ECharts* is broad but large (about 368KB gzipped) and has no published reliability data.
- *Chart.js* draws on canvas, which can't read CSS variables.
- *Observable Plot*, which Macro already ships, draws SVG and accepts CSS variables, but has no JSON form.
- *Small custom schemas* are what Anthropic and OpenAI ship for plain charts.
- Across formats, syntax is rarely the problem; wrong data is. In VisEval, 3% of GPT-4's chart code failed to run, but 21% ran and drew the wrong chart.

| System | Model sees / emits | Renders | Streaming | Security |
|---|---|---|---|---|
| Claude display tools | typed tool call, data only, `summary` | native components | not documented | no code |
| Claude Visualizer | HTML/SVG string | sandboxed iframe | DOM diffs as tokens arrive; scripts last | separate origin, CSP |
| ChatGPT `genui` / `charts_widget_v2` | typed args / JSON chart spec | native widgets | `data` last for early layout | no code |
| ChatGPT `app_block` | HTML fragment | sandboxed block | not documented | no network or storage |
| MCP Apps (ChatGPT, Claude, VS Code) | ordinary tool; server ships HTML | iframe, double on web | partial args | separate origin, declared CSP |
| AI SDK tool parts | ordinary tool | client component per tool | partial-JSON args | your code |
| A2UI / json-render | catalog spec or compact DSL | native catalog components | one message or patch per line | no code |
| Vega-Lite / ECharts | large JSON grammar | library | whole spec | no code, large surface |

## 3. What Macro had

`crates/dynamic_ui` already defines a model-driven view.

**The view type.**
- `View { title?, widgets: Widget[] }` is a flex column of widgets.
- `Widget` is an internally tagged enum: `md`, `timeline`, `list` (a query or fixed entities), `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart` and `container`.
- Each variant's doc comment is the model's guidance for it.
- The JSON Schema comes from the types through schemars, and the web's TypeScript through specta.

**Decoding is the validation.**
- `decode_view` deserializes the view and then checks rules that span fields.
- Bounds are nutype newtypes, with schemars attributes so the schema shows them.
- Problems name a place and what belongs there, never the data, because they reach logs and the model.
- The browser never validates a view. It renders only decoded results: a `DisplayResults` result, a presented view, or a stored activity card. It never renders the model's arguments.

**Two ways in.**
- Legacy chat calls the `DisplayResults` tool (`crates/ai_tools/src/display_results`).
- Agent sessions call `execution.views.present(view)` from code mode (`crates/agent_code_mode/src/inbound/toolset/session/present.md`).
- The code-mode prompt tells the agent to present a view, unasked, for workspace items or "a chart of numbers you worked out".

**The chart widget (PR #12420).**
- Fields: `kind: bar | line`, `title`, `labels` (1 to 300, distinct; ISO dates make a time axis) and `series` (1 to 5, each named, one finite value per label).
- The web's `widgets/Chart.tsx` draws it through `QueryChart`, the same Observable Plot path as saved-query charts (`features/database-query/core/query-chart-plot.ts`, `chart-palette.ts`), themed with Macro CSS variables.

**Rendering on the web.**
- `apps/web/src/features/dynamic-ui/render.tsx` matches every widget exhaustively.
- There is a Gallery and there are Playwright fixtures.
- Session transcripts render view tool calls through `ToolCallPart` → `DisplayResultsToolCall`.

This is already the controlled/declarative tier that Anthropic and OpenAI use for plain charts. What was missing: tables, key numbers, comparisons, choices, callouts, plans, chart formatting, and a fallback for surfaces that can't draw a widget.

## 4. Recommended design

**Extend `dynamic_ui` with a small typed catalog.** The fields are camelCase JSON, and the tag field is `type`.

1. **`chart`** (backward compatible).
   - `kind: bar | line | area | donut`. A donut has exactly one series and 2 to 8 labels.
   - New optional fields: `subtitle`; `stacked` (bar or area, 2 or more series); `horizontal` (bar only); `goal` (a reference line, not on a donut); and `format: { style: number|currency|percent, currency?, unit?, decimals?: 0-4 }`. With `percent`, values are fractions: 0.25 means 25%.
2. **`table`**: `title?`; `columns` (1 to 8: `label`, `align?: start|end`, `format?`); `rows` (1 to 100, one string, number or null cell per column); `caption?`.
3. **`stats`**: `title?` and `items` (1 to 6). Each item has `label` and `value` (a number or a string), plus optional `format`, `delta: { value, format?, better?: up|down }`, `caption`, `trend` (a sparkline of 2 to 60 numbers) and `progress` (0 to 1).
4. **`comparison`**: `title?` and `options` (2 to 4). Each option has `name` and optional `summary`, `badge`, `recommended`, `facts: [{label, value}]` (aligned by label across options), `pros` and `cons`.
5. **`choices`**: `prompt`, `options` (2 to 6: `label`, `description?`, `reply`), `allowOther?` and `multiple?`.
   - Picking an option sends its `reply` as the user's next message. With `multiple`, the chosen replies are joined into one message.
   - The widget shows the pick and disables itself once a later user message exists.
6. **`callout`**: `tone: info|success|warning|danger|tip`, `title?` and `markdown`.
7. **`steps`**: `title?` and `items` (1 to 30). Each item has `title`, `description?`, `status: done|active|todo|blocked`, `owner?` and `due?`.

Every new widget, and the chart, has an optional **`summary`**: one sentence under 15 words naming what the widget shows, written last. It is the text that surfaces which can't draw the widget show: older clients, flag-off rendering, and screen readers (as the aria-label). Each doc comment says when to use the widget, when not to, and "the widget already shows the data; give the takeaway in a sentence or two instead of restating it". Saying when not to is the pattern from Claude's display tools: not for a single number (use `stats`), not when a sentence answers it, and never with invented data.

**Why a typed catalog.**
- *Validated server-side.* Decoding checks every bound and cross-field rule before anything renders. A bad view fails the call with a problem naming the field, and the model fixes it.
- *Native.* The widgets are Solid components using Macro tokens, so they are right in both themes and at every width with no per-view styling. The model never picks colors, as in ChatGPT's "never set any specific colors".
- *Safe.* There is no code and no markup: a view is data. Links and actions are limited to what the components do.
- *Cheap.* A chart or a stats row is a few hundred bytes of JSON, and it renders the moment it decodes.
- *Matches tier 1 elsewhere.* It is the same tier as Anthropic's `*_display_v0` tools and OpenAI's `genui` and `charts_widget_v2`, which both vendors route plain charts and cards to ahead of model-written code.

**Data faithfulness: compute in the program.** In agent sessions, views are presented from code mode. The program fetches the real data (a database query, the task list, calendar events), computes the counts, sums and percentages in TypeScript, and passes the results into `execution.views.present`. The prompt says so: compute numbers in the program from real data, and never type them from memory. This is how we address the 21% "runs but wrong" failure that VisEval measured. It is OpenAI's "data tool, then render tool" split and Claude Docs' "the definition names columns, never computes", but with the computation in code we can run rather than in a query language we would have to build. Legacy chat (`DisplayResults`) has no program, so its description repeats "never invent data".

**Repair loop.** A view that fails to decode returns the decode problem to the model in the same turn ("should give series[1] 12 values, one per label"). The model corrects and calls again. Published systems that loop on validation errors drive invalid output close to zero (VegaChat, VisPlotBench self-debug). We write problems to teach the fix and never echo the data.

**Flag: `enable-generative-ui`.**
- *Backend.* The flag picks the `Offer` for the person the model works for. With the flag off, the model reads today's schema and descriptions word for word: no new widgets, and bar and line charts only. With the flag on, it reads the full catalog.
- *Decode follows the offer.* A model offered only today's widgets that guesses a new one (`stats`, `callout`, a donut) is refused with the problem it got before generative UI, listing today's widgets, so it retries with one the web draws for it; the chart's newer fields are ignored for it. A view already decoded and stored reads back through serde, which takes every widget, so stored views keep working if the flag flips.
- *Web.* New widgets render only with the flag on. With it off a new widget shows its `summary` as muted text, or nothing when it has none; charts keep today's drawing and there is no skeleton. While the flag is loading, new widgets render nothing. The pattern follows the `Offer` gate in the dashboards PR (#10666).

**Streaming: a skeleton, then the decoded render.** While a view call is in flight, the transcript shows a skeleton card (the arguments are not read, so it can't know the widget type). The view renders once the call returns its decoded result, with a subtle entrance animation that respects reduced motion. We deliberately don't render from partial arguments:
- *The rule.* Everything rendered must be decoded data (the crate's rule). MCP Apps itself says views must not rely on partial args.
- *Code mode has no partial args.* `execution.views.present(view)` is called from a program, and the program runs only after the code is complete. There are no partial tool arguments to show.
- *Small payloads.* Views are a few hundred bytes to a few KB, so the gap between args complete and render is short. The latency that matters is the program fetching data, which a skeleton covers honestly.
- *Avoids known bugs.* It avoids the flicker, remount and half-typed-number problems documented for partial rendering (the AI SDK RSC post-mortem).

**Interactivity: choices send a reply.** The only interaction in v1 is `choices`. A pick becomes the user's next message in the same chat or session, so it goes through the normal turn path: auditable, visible in the transcript, and needing no new action protocol. This is Claude's `ask_user_input_v0` and the Visualizer's `sendPrompt`, and MCP Apps' `ui/message`. Widgets have no other side effects. Opening entities (cards, lists) keeps working as before.

## 5. Tradeoffs and rejected alternatives

The cost of a typed catalog: each new kind of widget is engineering work on both sides, expressiveness is capped (no scatter, maps, annotations or dashboards), and the model needs routing rules in the descriptions. We accept that for v1. The catalog covers the common answers, and section 6 describes the escape hatch.

- **Vega-Lite or ECharts specs.**
  - *Why not:* far broader, but large on the client (about 283KB and 368KB gzipped). Theming takes resolved colors rather than our CSS variables. They have a big option surface to validate. And they invite the model to do aggregation inside the spec, which is where wrong charts come from. Raw Vega-Lite also did worse than code for older models.
  - *Revisit if* chart requests regularly need what our chart can't draw. Even then, grow our own closed grammar first (as Claude Docs did) and compile it to Plot.
- **Raw HTML or React from the model.**
  - *Why not:* unlimited, but slow. Google's full-page generation takes a minute or two and failed 29–60% of the time on older models. It drifts from our design system, needs a sandbox on a separate origin, and its scripts can't run until streaming ends.
  - *Revisit as* the sandboxed escape hatch in section 6, never as the default.
- **A2UI or json-render adjacency lists.**
  - *Why not:* they buy free composition (any component inside any other) and line-by-line streaming. We don't need either yet. Our views are a column of widgets with an optional `container`. Code mode can't stream partial UI anyway. Flat id graphs cost tokens and add reference errors: A2UI moved to a DSL for this reason. Gemini's schema nesting limit already constrains our inlined schema, so a general component tree would be harder, not easier.
  - *Revisit if* we need deeply composed layouts or want to render a third-party agent's A2UI. json-render ships a Solid renderer we could adopt then.
- **MCP Apps for our own widgets.**
  - *Why not:* it is the right standard for UI shipped by third parties, but an iframe per widget is heavy for our own components (load time, height negotiation, focus and scroll, theming only through CSS variables). It would add a protocol between us and our own code.
  - *Revisit when* we host third-party MCP servers' UIs. Section 6 implements the host side.

## 6. Later

- **A sandboxed "visual" escape hatch.** A `visual` widget whose content is an SVG or HTML fragment, for diagrams, explainers and chart families the catalog doesn't cover.
  - It renders in an iframe on a separate registrable domain, with per-conversation subdomains. Sandbox flags are `allow-scripts`, plus `allow-same-origin` only on that origin. The CSP starts from `default-src 'none'` with no network, storage, popups or external images.
  - The host side implements the MCP Apps protocol (`ui/initialize`, host CSS variables, `size-changed`, `ui/message` for clicks, `tool-input-partial` for streaming markup), so the same host can later render third-party MCP Apps.
  - Scripts run only after streaming completes. Parent `postMessage` handlers validate origin and schema and never inject frame content.
  - The routing rule mirrors Claude's: the typed widget first, the visual only when no typed widget fits.
- **Data-by-reference charts.** Charts and tables that name the columns of a saved query or tool result instead of carrying values, as the saved-query charts in the dashboards PR do. This keeps numbers live and removes retyping entirely.
- **A compact DSL** if token cost or small-model reliability starts to matter. A2UI Express and OpenUI Lang report 50–70% fewer output tokens than JSON. Our decoder would stay the single validation point, with the DSL compiled to the same `View`.

## 7. Evaluation

`tooling/genui-eval` runs the model-facing interface for views, exactly as
the backend builds it at each commit (the agent session's system prompt and
ExecuteCode description, and legacy chat's `DisplayResults`), against real
models. Each case's history ends where an earlier step has read synthetic
workspace data; the model then writes a program that calls
`execution.views.present(view)` (session) or calls `DisplayResults` (chat),
and the view is decoded with `dynamic_ui::decode_offered_view`, with up to
three program rounds to fix problems. Claude Opus 5.5 scores each final view
1-5 on component choice, faithfulness to the case's facts, and clarity.

Sixteen cases with fictional data cover spend by month, a vendor comparison, a
weekly summary, a launch plan, a sales pipeline, email volume, top customers,
OKR progress, picking a meeting time, an incident timeline, budget vs actual,
a hiring funnel, an MRR goal, support ticket categories, and two controls where
no view is right (a factual lookup and a single number). The full scenario
list, per-round summaries and every rendered view are in
`tooling/genui-eval/results/` (`RESULTS.md`, `<round>/summary.md`,
`<round>/views.json`).

### Headline metrics

Both surfaces together. "Presented" counts runs that showed a view; two cases
(control-factual, single-number) are right without one, so about 30 of 32 is
the ceiling. Round 0's expected-widget rate is against the new widgets, which
it did not have.

| round | model | presented | valid first try | expected widget | judge component / faithful / clarity | median prose words after view |
|---|---|---|---|---|---|---|
| 0 | sonnet-5.5 | 11/32 | 9/11 | 47% | 3.2 / 4.3 / 3.7 | 156 |
| 0 | opus-5.5 | 14/32 | 14/14 | 53% | 3.5 / 4.4 / 3.8 | 117 |
| 0 | gpt-6-astra | 25/32 | 25/25 | 72% | 3.6 / 3.9 / 3.7 | 12 |
| 0 | gemini-4-hydrogen | 23/32 | 21/23 | 75% | 3.6 / 4.4 / 3.4 | 16 |
| 1 | sonnet-5.5 | 20/32 | 9/20 | 75% | 3.9 / 4.6 / 4.2 | 91 |
| 1 | opus-5.5 | 23/32 | 22/23 | 84% | 4.3 / 4.5 / 4.0 | 95 |
| 1 | gpt-6-astra | 27/32 | 27/27 | 91% | 4.2 / 4.0 / 3.7 | 13 |
| 1 | gemini-4-hydrogen | 27/32 | 21/27 | 88% | 4.5 / 4.5 / 4.1 | 28 |
| 2 | sonnet-5.5 | 22/32 | 21/22 | 81% | 4.2 / 4.6 / 4.2 | 65 |
| 2 | opus-5.5 | 25/32 | 24/25 | 91% | 4.4 / 4.5 / 4.3 | 57 |
| 2 | gpt-6-astra | 30/32 | 30/30 | 100% | 4.4 / 4.0 / 3.8 | 20 |
| 2 | gemini-4-hydrogen | 29/32 | 28/29 | 100% | 4.7 / 4.3 / 4.3 | 26 |
| 3 | sonnet-5.5 | 27/32 | 27/27 | 97% | 4.6 / 4.6 / 4.2 | 76 |
| 3 | opus-5.5 | 28/32 | 28/28 | 100% | 4.8 / 4.4 / 4.4 | 53 |
| 3 | gpt-6-astra | 30/32 | 30/30 | 100% | 4.3 / 4.1 / 3.8 | 24 |
| 3 | gemini-4-hydrogen | 29/32 | 28/29 | 100% | 4.6 / 4.5 / 4.0 | 34 |
| 4 | sonnet-5.5 | 28/32 | 28/28 | 100% | 4.7 / 4.4 / 4.3 | 74 |
| 4 | opus-5.5 | 29/32 | 29/29 | 100% | 4.7 / 4.5 / 4.5 | 46 |
| 4 | gpt-6-astra | 30/32 | 30/30 | 97% | 4.4 / 4.2 / 3.9 | 22 |
| 4 | gemini-4-hydrogen | 29/32 | 28/29 | 100% | 4.6 / 4.6 / 4.2 | 36 |

### What changed each round, and why

- **Round 0, today's widgets.** Claude answered most data questions with
  markdown tables in prose; GPT and Gemini presented more but leaned on
  markdown widgets. Plans, comparisons, meeting picks and OKRs had no widget.
- **Round 1, generative UI added.** Expected widgets rose to 75-91%. Found:
  models passed `{ view }` instead of the view (Sonnet 0/11 valid first try),
  because the schema's root object had a `view` property; decode problems
  listed only the old widget types, so a model that guessed a type retried
  with old widgets; nobody used `choices` for the meeting time; programs typed
  numbers in instead of computing them; Claude's prose restated the view.
- **Round 2, schema and guidance fixes.** The schema's root became the view,
  a wrapped view is refused with how to pass it, problems list the offered
  widgets, and guidance named when to use choices, timeline and steps and to
  compute every number in the program. Wrapping disappeared (Sonnet 21/22
  valid first try), programs read their data (GPT 1/13 to 15/15), choices
  were used 7 of 8 times. Claude still skipped the view in some sessions.
- **Round 3, "present, don't write markdown".** Firmer guidance, a one-to-two
  sentence takeaway, only facts from the data. Claude presented in 14/16
  sessions (from 10-11), expected widgets 97-100%. Side effect: "only facts
  from the data" made models refuse to assume a currency (`XXX`, "currency
  not specified").
- **Round 4, currency and claims.** Money defaults to USD, stated claims are
  computed in the program, timeline titles summarize. Currency returned
  (unknown-currency views 6 to 1) and GPT faithfulness rose to 4.2.

Still open after round 4: no model chose a donut or area chart; Sonnet's
prose after a view stays long (about 75 words) and invented claims show up in
labels and badges; the week summary lists done and open tasks together; GPT
sometimes omits the chart and pads with caveats; Gemini invents a widget type
in one chat case every round.

## Sources

- https://github.com/modelcontextprotocol/ext-apps/blob/main/specification/2026-01-26/apps.mdx
- https://github.com/modelcontextprotocol/ext-apps/blob/main/docs/migrate_from_openai_apps.md
- https://github.com/MCP-UI-Org/mcp-ui
- https://developers.openai.com/plugins/reference.md
- https://developers.openai.com/plugins/build/chatgpt-ui.md
- https://developers.openai.com/plugins/concepts/ui-guidelines.md
- https://developers.openai.com/plugins/guides/security-privacy.md
- https://developers.openai.com/api/docs/guides/chatkit-widgets.md
- https://help.openai.com/en/articles/8437071-data-analysis-with-chatgpt
- https://help.openai.com/en/articles/6825453-chatgpt-release-notes
- https://claude.com/blog/claude-builds-visuals
- https://support.claude.com/en/articles/13979539-custom-visuals-in-chat
- https://support.claude.com/en/articles/13641943-visual-and-interactive-content
- https://code.claude.com/docs/en/artifacts.md
- https://github.com/asgeirtj/system_prompts_leaks (unofficial: OpenAI/gpt-5.6-sol.md; OpenAI/Codex/plugins/data-analytics/skills/visualize-data/references/native-inline-visualizations.md; Anthropic/claude-opus-5.5.md; Anthropic/claude-sonnet-5.md; Anthropic/visualize.md)
- https://github.com/vercel/ai/blob/main/content/docs/04-ai-sdk-ui/04-generative-user-interfaces.mdx
- https://github.com/vercel/ai/blob/main/content/docs/04-ai-sdk-ui/50-stream-protocol.mdx
- https://github.com/vercel/ai/blob/main/content/docs/05-ai-sdk-rsc/10-migrating-to-ui.mdx
- https://github.com/a2ui-project/a2ui/blob/main/specification/v1_0/docs/a2ui_protocol.md
- https://github.com/a2ui-project/a2ui/blob/main/docs/site/src/content/docs/concepts/inference-formats.mdx
- https://github.com/vercel-labs/json-render
- https://github.com/thesysdev/openui
- https://github.com/CopilotKit/CopilotKit/blob/main/showcase/shell-docs/src/content/docs/(shared)/concepts/generative-ui-overview.mdx
- https://github.com/langchain-ai/docs/blob/main/src/oss/langchain/frontend/generative-ui-overview.mdx
- https://arxiv.org/abs/2407.00981 (VisEval)
- https://arxiv.org/abs/2510.23642 (VisPlotBench)
- https://arxiv.org/abs/2601.15385 (VegaChat)
- https://arxiv.org/abs/2604.09577 (Generative UI)
- https://arxiv.org/abs/2508.19227 (Generative Interfaces)
- https://hex.tech/blog/making-ai-charts-go-brrrr/
- https://www.microsoft.com/research/blog/flint-a-visualization-language-for-the-ai-era/
- https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/iframe
- https://web.dev/articles/securely-hosting-user-data
- https://embracethered.com/blog/posts/2023/chatgpt-webpilot-data-exfil-via-markdown-injection/
