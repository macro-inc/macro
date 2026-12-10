"""Dense markdown for one agent session, written for agents that read many.

The main file has a header (model, turns, tool calls, failures, where the time
went, the slowest gaps) and, per turn, a step table followed by each tool
call's code and result cut to a budget. The uncut code and results go to a
side file, under the same step numbers. With the session's spans (`--datadog`)
tool steps take their start and end from their `execute_tool` span, and each
turn lists its model calls.
"""
import datetime
import json
import re

CODE_BUDGET = 1500
RESULT_BUDGET = 1200
TEXT_BUDGET = 1500
SLOWEST_GAPS = 8

AGENT_CONTEXT = re.compile(r"<m-agent-context>.*?</m-agent-context>", re.S)
CODE_TOOLS = {"ExecuteCode", "mcp__macro_internal__ExecuteCode"}
# Tools whose program is in `rawInput.input` rather than `rawInput.source`.
SHELL_TOOLS = {"BashCodeExecution", "TextEditorCodeExecution"}
# Code-mode statuses of a program that did not succeed.
FAILED_PROGRAM = ("failed", "timed_out", "cancelled")


def seconds(timestamp):
    return datetime.datetime.fromisoformat(timestamp.replace("Z", "+00:00")).timestamp()


def cut(text, budget):
    if len(text) <= budget:
        return text
    return text[:budget] + f"\n…[{len(text) - budget} more chars in the full file]"


def first_line(value):
    """The first non-blank line of `value`, a structured error as JSON."""
    text = value if isinstance(value, str) or value is None else json.dumps(value, ensure_ascii=False)
    for line in (text or "").splitlines():
        if line.strip():
            return line.strip()[:160]
    return ""


def prompt_text(params):
    parts = [part.get("text", "") for part in params.get("prompt") or [] if part.get("text")]
    return AGENT_CONTEXT.sub("[agent context]", "\n".join(parts)).strip()


def tool_name(update):
    meta = ((update.get("_meta") or {}).get("macro") or {})
    return meta.get("toolName") or update.get("title") or "?"


def result_body(update):
    raw = update.get("rawOutput")
    value = raw if raw is not None else update.get("content")
    if isinstance(value, str):
        return value
    return json.dumps(value, indent=1, ensure_ascii=False)


def failure(update, body):
    """The first error line of a finished call, or None when it succeeded.

    The same predicate as the HTML viewer's: the call failed, or its result
    reports a failed program or carries an error.
    """
    raw = update.get("rawOutput")
    error = raw.get("error") if isinstance(raw, dict) else None
    if update.get("status") == "failed":
        return first_line(error or body) or "failed"
    # Code mode returns a failed program as a result, not a failed call.
    if isinstance(raw, dict) and (raw.get("status") in FAILED_PROGRAM or error):
        return first_line(error or raw["status"]) or "failed"
    return None


def fence(text, info=""):
    """`text` in a code fence longer than any backtick run inside it."""
    longest = max((len(run) for run in re.findall(r"`+", text)), default=0)
    marks = "`" * max(3, longest + 1)
    return f"{marks}{info}\n{text}\n{marks}"


def union_seconds(intervals):
    """How long any of the intervals covers, overlaps counted once."""
    total, current = 0.0, None
    for start, end in sorted(interval for interval in intervals if interval[1] > interval[0]):
        if current and start <= current[1]:
            current[1] = max(current[1], end)
        else:
            if current:
                total += current[1] - current[0]
            current = [start, end]
    return total + (current[1] - current[0] if current else 0)


class Turn:
    def __init__(self, number, started, prompt):
        self.number = number
        self.started = started
        self.prompt = prompt
        self.steps = []
        self.ended = None
        self.last = started
        self.stop = None
        self.answer = []

    @property
    def bound(self):
        """When the turn ended, or its last frame when it never did."""
        return self.ended if self.ended is not None else self.last


class Step:
    def __init__(self, number, kind, started, gap, name=""):
        self.number = number
        self.kind = kind
        self.started = started
        self.gap = gap
        self.name = name
        self.ended = started
        self.chars = 0
        self.status = ""
        self.error = None
        self.code = None
        self.arguments = None
        self.result = None
        self.span = None
        # Its number among the turn's tool calls, the viewer's `#n`.
        self.tool_number = None

    @property
    def duration(self):
        return self.ended - self.started


def parse(frames, tool_spans=None):
    """Fold frames into turns of steps: think, say, or tool.

    A tool step with a span in `tool_spans` (by tool call id) runs from the
    span's start to its end instead of between its frames. A reused id takes
    its spans in order.
    """
    tool_spans = tool_spans or {}
    seen = {}
    turns = []
    turn = None
    step = None
    previous = None
    calls = {}
    for frame in frames:
        content = frame["content"]
        t = seconds(frame["t"])
        method = content.get("method")
        if method == "session/prompt":
            turn = Turn(len(turns) + 1, t, prompt_text(content.get("params") or {}))
            turns.append(turn)
            step, previous = None, t
            continue
        if turn is None:
            continue
        turn.last = t
        update = (content.get("params") or {}).get("update") or {}
        kind = update.get("sessionUpdate")
        if kind in ("agent_thought_chunk", "agent_message_chunk"):
            text = (update.get("content") or {}).get("text", "")
            wanted = "think" if kind == "agent_thought_chunk" else "say"
            if step is None or step.kind != wanted:
                step = Step(len(turn.steps) + 1, wanted, t, t - previous)
                turn.steps.append(step)
            step.chars += len(text)
            step.ended = t
            if wanted == "say":
                turn.answer.append(text)
        elif kind == "tool_call":
            turn.answer = []
            call_id = update.get("toolCallId")
            span = nth_span(tool_spans.get(call_id), seen.get(call_id, 0))
            seen[call_id] = seen.get(call_id, 0) + 1
            started = span["start_ms"] / 1000 if span else t
            step = Step(len(turn.steps) + 1, "tool", started, started - previous, tool_name(update))
            step.span = span
            step.tool_number = sum(1 for each in turn.steps if each.kind == "tool") + 1
            step.arguments = {}
            take_input(step, update.get("rawInput"))
            step.status = update.get("status") or "pending"
            calls[update.get("toolCallId")] = step
            turn.steps.append(step)
            if update.get("status") in ("completed", "failed"):
                finish(step, update, t)
            previous = step.ended
            continue
        elif kind == "tool_call_update":
            called = calls.get(update.get("toolCallId"))
            # A streamed call announces itself first and sends its arguments,
            # code included, in a later update.
            if called is not None:
                take_input(called, update.get("rawInput"))
            if update.get("status") not in ("completed", "failed"):
                continue
            step = None
            if called is not None:
                finish(called, update, t)
                previous = called.ended
                continue
        elif (content.get("result") or {}).get("stopReason"):
            turn.ended, turn.stop = t, content["result"]["stopReason"]
            step = None
        elif content.get("error") and "id" in content:
            turn.ended, turn.stop = t, "error: " + first_line(json.dumps(content["error"]))
            step = None
        else:
            continue
        previous = t
    return turns


def take_input(step, raw):
    """Fold a call's arguments into its step, its program apart as `code`."""
    if not raw:
        return
    raw = dict(raw)
    code = raw.pop("source", None)
    if code is None and step.name.removeprefix("mcp__macro_internal__") in SHELL_TOOLS:
        code = raw.pop("input", None)
    if code is not None:
        step.code = code
    step.arguments.update(raw)


def nth_span(spans, n):
    """The n-th span for a tool call id; an older export holds one, not a list."""
    if isinstance(spans, dict):
        spans = [spans]
    return spans[n] if spans and n < len(spans) else None


def finish(step, update, t):
    step.ended = step.span["end_ms"] / 1000 if step.span else t
    step.status = update.get("status")
    step.result = result_body(update)
    step.error = failure(update, step.result)
    if step.error:
        step.status = "failed"


class Totals:
    """What the header and the batch index say about a session."""

    def __init__(self, turns):
        steps = [step for turn in turns for step in turn.steps]
        tools = [step for step in steps if step.kind == "tool"]
        self.turns = len(turns)
        self.tool_calls = len(tools)
        self.failed = sum(1 for step in tools if step.error)
        self.code_runs = sum(1 for step in tools if step.name in CODE_TOOLS)
        self.model_time = sum(step.gap for step in steps)
        self.tool_time = sum(
            union_seconds([(step.started, step.ended) for step in turn.steps if step.kind == "tool"])
            for turn in turns
        )
        self.wall = sum(turn.bound - turn.started for turn in turns)


def _fmt_cost(usd):
    if usd is None:
        return "–"
    if usd == 0:
        return "$0.00"
    if usd < 0.01:
        return f"${usd:.4f}"
    return f"${usd:.2f}"


def _fmt_pct(value):
    return "–" if value is None else f"{value:.1f}%"


def _fmt_dur(ms):
    if ms is None:
        return "–"
    sec = ms / 1000
    if sec < 60:
        return f"{sec:.1f}s"
    mins, rem = divmod(round(sec), 60)
    return f"{mins}m{rem}s" if rem else f"{mins}m"


def _subagent_rollup_lines(summary):
    """Markdown section summarizing Parent vs. Subagents vs. Combined usage and child runs."""
    par = summary["parent"]
    sub = summary["subagents"]
    comb = summary["combined"]

    def row(label, usage, turns_n, tools_n, failed_n, time_text, bold=False):
        wrap = (lambda s: f"**{s}**") if bold else (lambda s: s)
        inp = f"{usage['input_tokens']:,}"
        cr = f"{usage['cache_read_tokens']:,}"
        cw = f"{usage['cache_write_tokens']:,}"
        out_tok = f"{usage['output_tokens']:,}"
        return (
            f"| {wrap(label)} | {wrap(_fmt_cost(usage['cost_usd']))} "
            f"| {wrap(inp)} | {wrap(cr)} | {wrap(cw)} | {wrap(out_tok)} "
            f"| {wrap(_fmt_pct(usage['cache_hit_pct']))} | {wrap(str(turns_n))} "
            f"| {wrap(str(tools_n))} | {wrap(str(failed_n))} | {wrap(time_text)} |"
        )

    wall_label = f"{_fmt_dur(summary['wall_clock_ms'])} wall"
    if summary["parallelism"] > 1.05:
        wall_label += f" ({summary['parallelism']:.1f}x)"

    lines = [
        "",
        "## Subagents rollup",
        "",
        "| scope | cost | input | cache read | cache write | output | cache hit | turns | tools | failed | time |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        row(f"Parent ({par['model_label']})", par["usage"], par["turns"], par["tool_calls"], par["failed_tools"],
            f"{_fmt_dur(par['active_ms'])} active"),
        row(f"Subagents ({sub['count']})", sub["usage"], sub["turns"], sub["tool_calls"], sub["failed_tools"],
            f"{_fmt_dur(sub['active_ms'])} active"),
        row("Combined", comb["usage"], comb["turns"], comb["tool_calls"], comb["failed_tools"],
            wall_label, bold=True),
        "",
        "| # | title | model | status | offset | duration | turns | tools | failed | cost | cache hit |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for child in summary["children"]:
        title = (child["title"] or "").replace("\r", " ").replace("\n", " ").replace("|", "/")
        model = child["model_label"]
        if child["model"] == "auto" and child["resolved_model"] and child["resolved_model"] != "auto":
            model = f"{model} (auto)"
        u = child["usage"]
        lines.append(
            f"| {child['index']} | {title} | {model} | {child['status']} "
            f"| +{_fmt_dur(child['offset_ms'])} | {_fmt_dur(child['duration_ms'])} "
            f"| {child['turns']} | {child['tool_calls']} | {child['failed_tools']} "
            f"| {_fmt_cost(u['cost_usd'])} | {_fmt_pct(u['cache_hit_pct'])} |"
        )
    return lines


def _subagent_trace_sections(export, summary, full):
    """Concise nested child trace sections appended to `<id>.md` (and uncut details to `<id>.full.md`)."""
    raw_by_id = {c["session"]["id"]: c for c in (export.get("subagents") or []) if c.get("session")}
    lines = ["", "## Subagent traces"]
    for child in summary["children"]:
        cid = child["id"]
        raw = raw_by_id.get(cid)
        u = child["usage"]
        model_desc = f"`{child['resolved_model']}`"
        if child["model"] == "auto" and child["resolved_model"] != "auto":
            model_desc = f"`{child['resolved_model']}` (configured `auto`)"
        links = []
        if child.get("delegate_call"):
            dc = child["delegate_call"]
            links.append(f"delegated at parent Turn {dc['turn']} #{dc['tool_number']}")
        if child.get("message_calls"):
            m_turns = ", ".join(f"Turn {m['turn']}" for m in child["message_calls"])
            links.append(f"follow-up via MessageRun ({m_turns})")
        if child.get("wakeup_turns"):
            w_turns = ", ".join(f"Turn {t}" for t in child["wakeup_turns"])
            links.append(f"woke parent at {w_turns}")

        lines += [
            "",
            f"### Subagent {child['index']}: {child['title']} ({child['status']}, {_fmt_dur(child['duration_ms'])})",
            "",
            f"- session `{cid}`, model {model_desc}, offset +{_fmt_dur(child['offset_ms'])}, "
            f"active {_fmt_dur(child['active_ms'])}, cost {_fmt_cost(u['cost_usd'])}",
            f"- tokens: in {u['input_tokens']:,}, cache read {u['cache_read_tokens']:,} "
            f"({_fmt_pct(u['cache_hit_pct'])}), cache write {u['cache_write_tokens']:,}, out {u['output_tokens']:,}",
            *(["- linkage: " + "; ".join(links)] if links else []),
        ]

        if child.get("rounds"):
            lines += [
                "",
                "LLM rounds:",
                "",
                "| # | at | took | model | input | cache read | cache write | output | cache hit | cost |",
                "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
            ]
            for r in child["rounds"]:
                at = f"+{_fmt_dur(max(r['start_ms'] - child['start_ms'], 0))}" if r["start_ms"] is not None else "–"
                lines.append(
                    f"| {r['n']} | {at} | {_fmt_dur(r['duration_ms'])} | {r.get('model') or ''} "
                    f"| {r['input_tokens']:,} | {r['cache_read_tokens']:,} | {r['cache_write_tokens']:,} "
                    f"| {r['output_tokens']:,} | {_fmt_pct(r['cache_hit_pct'])} | {_fmt_cost(r['cost_usd'])} |"
                )

        if not raw:
            continue
        cturns = parse(raw.get("frames") or [], (raw.get("spans") or {}).get("tools"))
        for cturn in cturns:
            took = f"{cturn.ended - cturn.started:.1f}s" if cturn.ended else "unfinished"
            lines += [
                "",
                f"#### Child {child['index']} Turn {cturn.number} ({took}, {cturn.stop or 'no stop'})",
                "",
                "| # | at | gap | kind | tool | size | took | status | error |",
                "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
            ]
            for step in cturn.steps:
                size = len(step.result or "") if step.kind == "tool" else step.chars
                step_took = f"{step.duration:.1f}s" if step.kind == "tool" else ""
                error = (step.error or "").replace("|", "\\|")
                lines.append(
                    f"| {step.number} | +{step.started - cturn.started:.1f}s | {step.gap:.1f}s | {step.kind} "
                    f"| {step.name} | {size} | {step_took} | {step.status} | {error} |"
                )
            for step in cturn.steps:
                if step.kind != "tool":
                    continue
                full.append(f"## Subagent {child['index']} ({cid}) {cturn.number}.{step.number} {step.name}\n")
                if step.arguments:
                    full.append("Args:\n" + fence(json.dumps(step.arguments, ensure_ascii=False), "json") + "\n")
                if step.code:
                    full.append(fence(step.code.rstrip(), "js") + "\n")
                if step.result is not None:
                    full.append("Result:\n" + fence(step.result) + "\n")
            answer = "".join(cturn.answer).strip()
            if answer:
                lines += ["", "Final reply:", "", cut(answer, TEXT_BUDGET)]
    return lines


def render(export, contexts=()):
    """The main markdown and the side file of uncut code and results.
    `contexts` is `turn_context.for_session(export, ...)`, one per turn."""
    import subagents

    session = export["session"]
    spans = export.get("spans")
    turns = parse(export["frames"], (spans or {}).get("tools"))
    totals = Totals(turns)
    summary = subagents.analyze(export)
    sid = session.get("id")

    usage_bullets = []
    comb_usage = summary["combined"]["usage"]
    if summary["has_subagents"]:
        sub = summary["subagents"]
        usage_bullets.append(
            f"- subagents: {sub['count']} runs ({sub['completed']} done, {sub['stopped']} stopped, "
            f"{sub['failed']} failed, {sub['running']} running), combined wall {_fmt_dur(summary['wall_clock_ms'])}, "
            f"combined cost {_fmt_cost(comb_usage['cost_usd'])} "
            f"(parent {_fmt_cost(summary['parent']['usage']['cost_usd'])} + "
            f"subagents {_fmt_cost(sub['usage']['cost_usd'])}), "
            f"cache hit {_fmt_pct(comb_usage['cache_hit_pct'])}"
        )
    elif comb_usage["has_cost"] or comb_usage["total_tokens"] > 0:
        usage_bullets.append(
            f"- usage: cost {_fmt_cost(comb_usage['cost_usd'])}, "
            f"tokens in {comb_usage['input_tokens']:,} / cache read {comb_usage['cache_read_tokens']:,} "
            f"({_fmt_pct(comb_usage['cache_hit_pct'])}) / cache write {comb_usage['cache_write_tokens']:,} "
            f"/ out {comb_usage['output_tokens']:,}"
        )

    out = [
        f"# {session.get('name') or 'Untitled session'}",
        "",
        f"- session `{sid}`, model `{session.get('model')}`, created {session.get('created_at')}",
        f"- {totals.turns} turns, {totals.tool_calls} tool calls ({totals.failed} failed), "
        f"{totals.code_runs} code runs",
        f"- turn wall time {totals.wall:.0f}s: model gaps {totals.model_time:.0f}s, "
        f"tool time {totals.tool_time:.0f}s, "
        f"other {max(totals.wall - totals.model_time - totals.tool_time, 0):.0f}s",
        *usage_bullets,
        "- times are when each frame was appended (its log id); tool times come from "
        + ("their execute_tool spans" if spans else "their frames, so streamed output between "
           "them counts as tool time; pass --datadog for span timings"),
    ]
    if summary["has_subagents"]:
        out += _subagent_rollup_lines(summary)
    out += [
        "",
        "## Slowest gaps",
        "",
        "| turn | step | gap | before |",
        "| --- | --- | --- | --- |",
    ]
    ranked = sorted(
        ((turn, step) for turn in turns for step in turn.steps), key=lambda pair: -pair[1].gap
    )[:SLOWEST_GAPS]
    for turn, step in ranked:
        out.append(f"| {turn.number} | {step.number} | {step.gap:.1f}s | {step.kind} {step.name} |")
    flagged = [(context["turn"], found) for context in contexts for found in context["flags"]]
    if flagged:
        out += ["", "## Flags", ""]
        out += [f"- turn {number} `{found['id']}` ({found['level']}): {flag_text(found)}" for number, found in flagged]
    if totals.failed:
        out += ["", "## Failures", ""]
        for turn in turns:
            for step in turn.steps:
                if step.error:
                    out.append(f"- turn {turn.number} step {step.number} `{step.name}`: {step.error}")

    full = [f"# Full code and results: {sid}", ""]
    written = {}
    wakeups_by_turn = summary["parent"]["wakeups"]
    for turn in turns:
        took = f"{turn.ended - turn.started:.0f}s" if turn.ended else "unfinished"
        turn_wakeups = wakeups_by_turn.get(str(turn.number)) or []
        wakeup_tag = ""
        if turn_wakeups:
            names = ", ".join(wk.get("title") or wk.get("run_id") or "subagent" for wk in turn_wakeups)
            label = "reactive wakeup" if any(wk.get("system_turn", True) for wk in turn_wakeups) else "subagent update"
            wakeup_tag = f" [{label}: {names}]"
        out += [
            "",
            f"## Turn {turn.number}{wakeup_tag} ({took}, {turn.stop or 'no stop'})",
            "",
            "Prompt:",
            "",
            "> " + cut(turn.prompt, TEXT_BUDGET).replace("\n", "\n> "),
            *(context_lines(contexts[turn.number - 1]) if contexts else []),
            "",
            "| # | at | gap | kind | tool | size | took | status | error |",
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        ]
        for step in turn.steps:
            size = len(step.result or "") if step.kind == "tool" else step.chars
            took = f"{step.duration:.1f}s" if step.kind == "tool" else ""
            error = (step.error or "").replace("|", "\\|")
            out.append(
                f"| {step.number} | +{step.started - turn.started:.1f}s | {step.gap:.1f}s | {step.kind} "
                f"| {step.name} | {size} | {took} | {step.status} | {error} |"
            )
        for step in turn.steps:
            if step.kind != "tool":
                continue
            out.append(f"\n### {turn.number}.{step.number} {step.name}\n")
            full.append(f"## {turn.number}.{step.number} {step.name}\n")
            if step.arguments:
                arguments = json.dumps(step.arguments, ensure_ascii=False)
                out.append("Args: `" + cut(arguments, RESULT_BUDGET).replace("`", "'") + "`\n")
                full.append("Args:\n" + fence(arguments, "json") + "\n")
            if step.code:
                out.append(fence(cut(step.code.rstrip(), CODE_BUDGET), "js") + "\n")
                full.append(fence(step.code.rstrip(), "js") + "\n")
            if step.result is not None:
                out.append("Result:\n" + fence(cut(step.result, RESULT_BUDGET)))
                full.append("Result:\n" + fence(step.result) + "\n")
        calls = model_calls(spans, turn) if spans else []
        if calls:
            out += [
                "",
                "Model calls:",
                "",
                "| at | took | first chunk | model | input | cache read | cache write | output | finish | largest prompt parts |",
                "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
            ]
            for call in calls:
                largest = sorted(call["prompt_bytes"].items(), key=lambda part: -part[1])[:3]
                out.append(
                    f"| +{call['start_ms'] / 1000 - turn.started:.1f}s "
                    f"| {(call['end_ms'] - call['start_ms']) / 1000:.1f}s "
                    f"| {seconds_text(call['first_chunk_ms'])} {call['first_chunk_kind'] or ''} "
                    f"| {call['model']} | {count_text(call['input_tokens'])} "
                    f"| {count_text(call['cache_read_tokens'])} | {count_text(call['cache_write_tokens'])} "
                    f"| {count_text(call['output_tokens'])} | {', '.join(call['finish_reasons'] or [])} "
                    f"| {', '.join(f'{name} {size / 1000:.0f} KB' for name, size in largest)} |"
                )
        answer = "".join(turn.answer).strip()
        if answer:
            out += ["", "Answer:", "", cut(answer, TEXT_BUDGET)]
        literal = contexts[turn.number - 1].get("literal") if contexts else None
        for part in (literal or {}).get("parts") or []:
            if part.get("text") is None:
                continue
            full.append(f"## {turn.number} literal {part['label']} ({part['status']})\n")
            if part["hash"] in written:
                full.append(f"Same text as turn {written[part['hash']]}.\n")
                continue
            written[part["hash"]] = turn.number
            full.append(fence(part["text"]) + "\n")
    if summary["has_subagents"]:
        out += _subagent_trace_sections(export, summary, full)
    return "\n".join(out) + "\n", "\n".join(full) + "\n"


def context_lines(context):
    """The turn's context (docs, tools, prompt parts) and flags, as a list."""
    lines = ["", "Context:", ""]
    docs = context["documentation"]
    if docs:
        entities = ", ".join(docs["entities"]) or "none"
        lines.append(
            f"- SDK docs: {docs['status']}, {count_text(docs['selected'])} selected ({entities}), "
            f"<macro_sdk> {count_text(docs['bytes'])} bytes, guidance {docs['guidance']}, trace `{docs['trace_id']}`"
        )
    else:
        lines.append("- SDK docs: no select_documentation span")
    tools = context["tools"]
    eager = tools["eager"]
    names = "unknown (the eager lists in the source could not be read)" if eager["names"] is None \
        else ", ".join(eager["names"]) or "none named"
    lines.append(
        f"- eager tools: {count_text(eager['count'])} per span, {kilobytes(eager['bytes'])}; "
        f"named from source: {names}"
    )
    loaded = ", ".join(f"{entry['name']} ({entry['via']} step {entry['step']})" for entry in tools["loaded"])
    lines.append(
        f"- loaded tools: {count_text(tools['loaded_count'])} per span, {kilobytes(tools['loaded_bytes'])}; "
        f"{loaded or 'none loaded this turn'}"
    )
    lines.append(
        f"- deferred MCP tools offered: "
        f"{'unknown' if tools['deferred'] is None else len(tools['deferred'])} of {tools['offered']} listed"
        + (" (listing cut short)" if tools["offered_cut"] else "")
    )
    if context["prompt"]["largest"]:
        parts = [
            f"{name} {kilobytes(size)}"
            for group in context["prompt"]["largest"] for name, size in group["parts"].items()
        ]
        lines.append(f"- largest prompt of {context['prompt']['calls']} model calls: {', '.join(parts)}")
    literal = context.get("literal")
    if literal:
        lines += literal_lines(literal)
    for found in context["flags"]:
        lines.append(f"- **flag** `{found['id']}` ({found['level']}): {flag_text(found)}")
    return lines


def literal_lines(literal):
    """How each rebuilt prompt part compares with the span; texts go to the full file."""
    commit = literal.get("commit")
    where = (
        f"reconstructed from source at `{commit['sha'][:11]}`, "
        f"{'exact' if commit['exact'] else '**inferred**'}: {commit['reason']}"
    ) if commit else "no commit"
    if literal.get("error"):
        return [f"- literal prompt parts: **not rebuilt** ({where}): {literal['error'][:300]}"]
    lines = [f"- literal prompt parts, {where} (texts in the full file):"]
    for part in literal["parts"]:
        status = "**MISMATCH**" if part["status"] == "mismatch" else part["status"]
        size = f"span {kilobytes(part['span_bytes'])}" if part["bytes"] is None else (
            f"{kilobytes(part['bytes'])}, span {kilobytes(part['span_bytes'])}"
        )
        lines.append(f"  - {part['label']}: {status}, {size}" + (f" ({part['note']})" if part["note"] else ""))
    return lines


def flag_text(found):
    steps = found.get("steps")
    return found["text"] + (f" (steps {', '.join(str(step) for step in steps)})" if steps else "")


def kilobytes(size):
    return "? KB" if size is None else f"{size / 1000:.1f} KB"


def model_calls(spans, turn):
    """The model calls that started within the turn (up to its last frame
    when it never ended)."""
    return [
        call for call in spans["model_calls"]
        if turn.started <= call["start_ms"] / 1000 <= turn.bound
    ]


def seconds_text(millis):
    return "" if millis is None else f"{millis / 1000:.1f}s"


def count_text(value):
    return "" if value is None else f"{value:.0f}"


def index_row(export, contexts=()):
    session = export["session"]
    totals = Totals(parse(export["frames"], (export.get("spans") or {}).get("tools")))
    flags = sorted({
        found["id"]
        for context in contexts
        for found in context["flags"] if found["level"] == "warn"
    })
    name = (session.get("name") or "").replace("|", "/")
    return (
        f"| [{session['id']}]({session['id']}.md) | {name} | {session.get('model')} "
        f"| {str(session.get('created_at'))[:16]} | {totals.turns} | {totals.tool_calls} "
        f"| {totals.failed} | {totals.wall:.0f}s | {totals.model_time:.0f}s | {totals.tool_time:.0f}s "
        f"| {', '.join(flags)} |"
    )


def index(rows, filters):
    shown = {key: value for key, value in filters.items() if key in (
        "env", "since", "until", "owner", "model", "include_routines", "min_seconds", "min_tools", "limit",
        "datadog",
    ) and value not in (None, "", False, 0)}
    return "\n".join([
        "# Agent sessions",
        "",
        "Filters: " + ", ".join(f"{key}={value}" for key, value in shown.items()),
        "",
        "Each session has `<id>.md` (summary) and `<id>.full.md` (uncut code and results).",
        "",
        "| session | name | model | created | turns | tools | failed | wall | model gaps | tool time | flags |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
        *rows,
    ]) + "\n"
