"""Subagent rollup, timeline alignment, and reactive wakeup linkage.

Pure stdlib helpers shared by the HTML viewer (via rendered payload),
markdown_export.py, and unit tests. Gracefully handles legacy exports that
lack `subagents`, `usage`, or `notifications`.
"""
import datetime
import html
import json
import re

import markdown_export

SUBAGENT_TOOLS = {"Delegate", "MessageRun", "ReadRun", "StopRun", "ListRuns"}
NOTIFICATION_TAG = re.compile(
    r'<m-notification\s+([^>]+)>([\s\S]*?)</m-notification>'
)
NOTIFICATIONS_BLOCK = re.compile(r'<m-notifications>[\s\S]*?</m-notifications>')
AGENT_CONTEXT_BLOCK = re.compile(r'<agent-context>[\s\S]*?</agent-context>')
ATTR_RE = re.compile(r'([a-zA-Z0-9_-]+)="([^"]*)"')


def iso_ms(value):
    """Parse an ISO / Postgres timestamp string into epoch milliseconds, or None."""
    if not value:
        return None
    text = str(value).strip().replace(" ", "T")
    text = re.sub(
        r"\.(\d{1,6})\d*",
        lambda match: "." + match.group(1).ljust(6, "0"),
        text,
        count=1,
    )
    text = re.sub(r"([+-]\d\d)$", r"\1:00", text.replace("Z", "+00:00"))
    try:
        return datetime.datetime.fromisoformat(text).timestamp() * 1000
    except ValueError:
        return None


def short_model_name(model):
    """Readable short badge label for a model id."""
    if not model:
        return "unknown"
    raw = str(model).strip()
    if raw == "auto":
        return "auto"
    base = raw.split("/")[-1]
    lower = base.lower()
    patterns = [
        (r"claude-opus-(\d+)[.-](\d+)", lambda m: f"Opus {m.group(1)}.{m.group(2)}"),
        (r"claude-sonnet-(\d+)[.-](\d+)", lambda m: f"Sonnet {m.group(1)}.{m.group(2)}"),
        (r"claude-haiku-(\d+)[.-](\d+)", lambda m: f"Haiku {m.group(1)}.{m.group(2)}"),
        (r"gemini-\d+(?:\.\d+)?-hydrogen", lambda _: "Hydrogen"),
        (r"gemini-\d+(?:\.\d+)?-neon-low", lambda _: "Neon Low"),
        (r"gemini-\d+(?:\.\d+)?-neon-high", lambda _: "Neon High"),
        (r"gemini-\d+(?:\.\d+)?-neon", lambda _: "Neon"),
        (r"gemini-\d+(?:\.\d+)?-flash", lambda _: "Flash"),
        (r"gemini-\d+(?:\.\d+)?-pro", lambda _: "Gemini Pro"),
        (r"gpt-([\d.]+)-mini", lambda m: f"GPT-{m.group(1)} mini"),
        (r"gpt-([\d.]+)", lambda m: f"GPT-{m.group(1)}"),
    ]
    for pattern, formatter in patterns:
        match = re.search(pattern, lower)
        if match:
            return formatter(match)
    return base


def _num(value):
    if value is None or isinstance(value, bool):
        return 0
    try:
        return float(value)
    except (TypeError, ValueError):
        return 0


def summarize_usage(usage_rows, spans=None, configured_model=None):
    """Aggregate cost, tokens, cache hit %, and resolved primary model."""
    rows = list(usage_rows or [])
    input_tok = 0
    output_tok = 0
    cache_read = 0
    cache_write = 0
    cost_usd = 0.0
    has_cost = False
    model_calls = 0
    model_weights = {}

    if rows:
        for row in rows:
            inp = int(_num(row.get("input_tokens")))
            out = int(_num(row.get("output_tokens")))
            cr = int(_num(row.get("cache_read_input_tokens", row.get("cache_read_tokens"))))
            cw = int(_num(row.get("cache_write_input_tokens", row.get("cache_write_tokens"))))
            input_tok += inp
            output_tok += out
            cache_read += cr
            cache_write += cw
            if row.get("total") is not None:
                cost_usd += float(_num(row.get("total")))
                has_cost = True
            feature = row.get("feature") or "agent_session"
            if feature == "agent_session":
                model_calls += 1
                model_name = row.get("model")
                if model_name:
                    weight = inp + out + cr + cw
                    model_weights[model_name] = model_weights.get(model_name, 0) + weight
    elif spans and spans.get("model_calls"):
        for call in spans["model_calls"]:
            inp = int(_num(call.get("input_tokens")))
            out = int(_num(call.get("output_tokens")))
            cr = int(_num(call.get("cache_read_tokens")))
            cw = int(_num(call.get("cache_write_tokens")))
            input_tok += inp
            output_tok += out
            cache_read += cr
            cache_write += cw
            model_calls += 1
            model_name = call.get("model")
            if model_name:
                model_weights[model_name] = model_weights.get(model_name, 0) + inp + out + cr + cw

    resolved = _pick_primary_model(model_weights, configured_model)
    total_prompt = input_tok + cache_read + cache_write
    total_tokens = total_prompt + output_tok
    cache_hit_pct = round(cache_read / total_prompt * 100, 1) if total_prompt > 0 else None

    return {
        "cost_usd": round(cost_usd, 6) if has_cost else None,
        "has_cost": has_cost,
        "input_tokens": input_tok,
        "output_tokens": output_tok,
        "cache_read_tokens": cache_read,
        "cache_write_tokens": cache_write,
        "total_prompt_tokens": total_prompt,
        "total_tokens": total_tokens,
        "cache_hit_pct": cache_hit_pct,
        "model_calls": model_calls,
        "resolved_model": resolved,
    }


def _pick_primary_model(model_weights, configured_model):
    """Resolve the session's primary model (especially when configured as `auto`)."""
    if configured_model and configured_model != "auto":
        return configured_model
    if not model_weights:
        return configured_model
    # Pick the model with the most tokens; deprioritize tiny router/helper models
    # when a larger primary model is present.
    non_mini = {
        name: weight for name, weight in model_weights.items()
        if "mini" not in name.lower() and "haiku" not in name.lower() and "jev" not in name.lower()
    }
    pool = non_mini or model_weights
    return max(pool.items(), key=lambda pair: pair[1])[0]


def combine_usage(usages):
    """Sum multiple `summarize_usage` dicts into one rolled-up usage dict."""
    input_tok = sum(u["input_tokens"] for u in usages)
    output_tok = sum(u["output_tokens"] for u in usages)
    cache_read = sum(u["cache_read_tokens"] for u in usages)
    cache_write = sum(u["cache_write_tokens"] for u in usages)
    has_cost = any(u["has_cost"] for u in usages)
    cost_usd = round(sum(u["cost_usd"] or 0.0 for u in usages), 6) if has_cost else None
    model_calls = sum(u["model_calls"] for u in usages)
    total_prompt = input_tok + cache_read + cache_write
    total_tokens = total_prompt + output_tok
    cache_hit_pct = round(cache_read / total_prompt * 100, 1) if total_prompt > 0 else None
    return {
        "cost_usd": cost_usd,
        "has_cost": has_cost,
        "input_tokens": input_tok,
        "output_tokens": output_tok,
        "cache_read_tokens": cache_read,
        "cache_write_tokens": cache_write,
        "total_prompt_tokens": total_prompt,
        "total_tokens": total_tokens,
        "cache_hit_pct": cache_hit_pct,
        "model_calls": model_calls,
    }


def _parse_prompt_notification_xml(prompt_parts):
    """Fallback parser for `<m-notifications><m-notification ...>` text."""
    text = "\n".join(part.get("text", "") for part in prompt_parts if isinstance(part, dict))
    if "<m-notification" not in text:
        return []
    found = []
    for attrs_raw, body_raw in NOTIFICATION_TAG.findall(text):
        attrs = dict(ATTR_RE.findall(attrs_raw))
        payload = {}
        try:
            payload = json.loads(html.unescape(body_raw.strip()))
        except ValueError:
            payload = {"summary": html.unescape(body_raw.strip())}
        found.append({
            "id": attrs.get("id"),
            "kind": attrs.get("kind") or "notification",
            "run_id": attrs.get("subject"),
            "created_at": attrs.get("at"),
            "payload": payload,
        })
    return found


def _is_subagent_notification(kind, run_id, child_ids):
    """True when a notification belongs to a subagent lifecycle event."""
    if str(kind or "").startswith("subagent."):
        return True
    return bool(child_ids and run_id and run_id in child_ids)


def _closest_notification_row(rows, target_ms):
    """Pick the notification DB row whose created_at is closest to target_ms."""
    if not rows:
        return None
    if target_ms is None or len(rows) == 1:
        return rows[0]

    def distance(row):
        row_ms = iso_ms(row.get("created_at") or row.get("delivered_at"))
        return abs(row_ms - target_ms) if row_ms is not None else float("inf")

    return min(rows, key=distance)


def _prompt_has_user_text(prompt_parts):
    """True if prompt text remains once notification and agent-context tags are removed."""
    text = "\n".join(part.get("text", "") for part in prompt_parts if isinstance(part, dict))
    stripped = NOTIFICATIONS_BLOCK.sub("", text)
    stripped = AGENT_CONTEXT_BLOCK.sub("", stripped)
    return bool(stripped.strip())


def extract_wakeups(frames, notifications=None, child_ids=None):
    """Map 1-based parent turn numbers to subagent wakeup notification lists."""
    by_id = {}
    by_subject = {}
    for row in notifications or []:
        if row.get("id"):
            by_id[row["id"]] = row
        subject = row.get("subject_id") or row.get("subjectId")
        if subject:
            by_subject.setdefault(subject, []).append(row)

    wakeups = {}
    turn_number = 0
    for frame in frames or []:
        content = frame.get("content") or {}
        if content.get("method") != "session/prompt":
            continue
        turn_number += 1
        params = content.get("params") or {}
        meta_notifs = (params.get("_meta") or {}).get("macro.dev/notifications")
        raw_items = []
        if isinstance(meta_notifs, dict) and meta_notifs.get("notifications"):
            system_turn = bool(meta_notifs.get("systemTurn", True))
            for item in meta_notifs["notifications"]:
                raw_items.append({
                    "id": item.get("id"),
                    "kind": item.get("kind") or "notification",
                    "run_id": item.get("subjectId") or item.get("subject_id"),
                    "created_at": item.get("createdAt") or item.get("created_at"),
                    "payload": item.get("payload") or {},
                })
        else:
            prompt_parts = params.get("prompt") or []
            raw_items = _parse_prompt_notification_xml(prompt_parts)
            system_turn = not _prompt_has_user_text(prompt_parts)

        if not raw_items:
            continue

        enriched = []
        turn_ms = iso_ms(frame.get("t"))
        for item in raw_items:
            item_kind = item.get("kind")
            item_run_id = item.get("run_id")
            if not _is_subagent_notification(item_kind, item_run_id, child_ids):
                continue

            db_row = by_id.get(item.get("id"))
            if not db_row and item_run_id:
                target_ms = iso_ms(item.get("created_at")) or turn_ms
                db_row = _closest_notification_row(by_subject.get(item_run_id, []), target_ms)
            payload = item.get("payload") or (db_row.get("payload") if db_row else {}) or {}
            created_at = item.get("created_at") or (db_row.get("created_at") if db_row else None)
            enriched.append({
                "id": item.get("id") or (db_row.get("id") if db_row else None),
                "kind": item_kind or (db_row.get("kind") if db_row else "subagent.finished"),
                "run_id": item_run_id or (db_row.get("subject_id") if db_row else None),
                "title": payload.get("title"),
                "status": payload.get("status"),
                "model": payload.get("model"),
                "summary": payload.get("summary"),
                "system_turn": system_turn,
                "cost_usd": _num(payload.get("costUsd")) if payload.get("costUsd") is not None else None,
                "created_at": created_at,
                "created_ms": iso_ms(created_at),
                "delivered_at": db_row.get("delivered_at") if db_row else frame.get("t"),
                "turn_ms": turn_ms,
                "turn": turn_number,
            })
        if enriched:
            wakeups[turn_number] = enriched
    return wakeups


def extract_parent_subagent_calls(frames):
    """Extract parent Delegate / MessageRun / ReadRun / StopRun calls linked to child runIds."""
    calls = []
    by_call_id = {}
    turn_number = 0
    turn_tool_number = 0

    for frame in frames or []:
        content = frame.get("content") or {}
        t_ms = iso_ms(frame.get("t"))
        if content.get("method") == "session/prompt":
            turn_number += 1
            turn_tool_number = 0
            continue
        if turn_number == 0:
            continue
        update = (content.get("params") or {}).get("update") or {}
        kind = update.get("sessionUpdate")
        if kind == "tool_call":
            turn_tool_number += 1
            raw_name = ((update.get("_meta") or {}).get("macro") or {}).get("toolName") or update.get("title") or ""
            name = raw_name.removeprefix("mcp__macro_internal__")
            if name not in SUBAGENT_TOOLS:
                continue
            record = {
                "tool": name,
                "tool_call_id": update.get("toolCallId"),
                "turn": turn_number,
                "tool_number": turn_tool_number,
                "start_ms": t_ms,
                "end_ms": t_ms,
                "status": update.get("status") or "pending",
                "run_id": None,
                "title": None,
                "model": None,
                "mode": None,
                "task": None,
                "message": None,
            }
            _merge_subagent_call_io(record, update.get("rawInput"), update.get("rawOutput"))
            by_call_id[record["tool_call_id"]] = record
            calls.append(record)
        elif kind == "tool_call_update":
            record = by_call_id.get(update.get("toolCallId"))
            if not record:
                continue
            _merge_subagent_call_io(record, update.get("rawInput"), update.get("rawOutput"))
            if update.get("status"):
                record["status"] = update["status"]
            if update.get("status") in ("completed", "failed") and t_ms is not None:
                record["end_ms"] = t_ms
    return calls


def _merge_subagent_call_io(record, raw_in, raw_out):
    if isinstance(raw_in, dict):
        if raw_in.get("runId"):
            record["run_id"] = raw_in["runId"]
        if raw_in.get("title"):
            record["title"] = raw_in["title"]
        if raw_in.get("model"):
            record["model"] = raw_in["model"]
        if raw_in.get("mode"):
            record["mode"] = raw_in["mode"]
        if raw_in.get("task"):
            record["task"] = raw_in["task"]
        if raw_in.get("message"):
            record["message"] = raw_in["message"]
    if isinstance(raw_out, dict):
        if raw_out.get("runId"):
            record["run_id"] = raw_out["runId"]
        if raw_out.get("title") and not record["title"]:
            record["title"] = raw_out["title"]
        if raw_out.get("model") and not record["model"]:
            record["model"] = raw_out["model"]
        if raw_out.get("mode") and not record["mode"]:
            record["mode"] = raw_out["mode"]


def infer_child_status(child_export, turns, notif_statuses, has_stop_call):
    """Determine normalized status: completed | running | stopped | failed."""
    session = child_export.get("session") or {}
    turn_state = session.get("turn_state")
    if turn_state in ("running", "starting", "stopping", "blocked"):
        return "running"
    if turn_state == "failed":
        return "failed"

    last_stop = turns[-1].stop if turns else None
    if last_stop:
        if last_stop == "cancelled":
            return "stopped"
        if str(last_stop).startswith("error"):
            return "failed"
        if last_stop in ("end_turn", "max_tokens"):
            return "completed"

    for status in reversed(notif_statuses):
        if status in ("cancelled", "stopped"):
            return "stopped"
        if status in ("failed", "error"):
            return "failed"
        if status == "completed":
            return "completed"

    if has_stop_call:
        return "stopped"
    if turns and turns[-1].ended is None:
        return "running"
    return "completed" if turns else "stopped"


def build_llm_rounds(child_export, turns):
    """Per-LLM-call rows for a child, preferring Datadog spans and falling back to ai_usage."""
    spans = child_export.get("spans") or {}
    model_calls = spans.get("model_calls") or []
    usage_rows = [
        row for row in (child_export.get("usage") or [])
        if (row.get("feature") or "agent_session") == "agent_session"
    ]
    if model_calls:
        usage_times = [iso_ms(row.get("created_at")) for row in usage_rows]
        used_usage = set()
        same_count = len(model_calls) == len(usage_rows)
        rounds = []
        for idx, call in enumerate(model_calls, 1):
            start_ms = call.get("start_ms")
            end_ms = call.get("end_ms")
            inp = int(_num(call.get("input_tokens")))
            out = int(_num(call.get("output_tokens")))
            cr = int(_num(call.get("cache_read_tokens")))
            cw = int(_num(call.get("cache_write_tokens")))
            prompt_tok = inp + cr + cw

            # Match cost from ai_usage: positionally when counts match, otherwise by closest timestamp.
            matched_row = None
            if same_count:
                matched_row = usage_rows[idx - 1]
            elif end_ms is not None:
                best_i = None
                best_delta = 10_000.0
                for u_idx, u_ms in enumerate(usage_times):
                    if u_idx in used_usage or u_ms is None:
                        continue
                    delta = abs(u_ms - end_ms)
                    if delta < best_delta:
                        best_delta = delta
                        best_i = u_idx
                if best_i is not None:
                    used_usage.add(best_i)
                    matched_row = usage_rows[best_i]

            matched_cost = None
            if matched_row and matched_row.get("total") is not None:
                matched_cost = round(float(_num(matched_row["total"])), 6)
            rounds.append({
                "n": idx,
                "source": "span",
                "model": call.get("model"),
                "start_ms": start_ms,
                "end_ms": end_ms,
                "duration_ms": (end_ms - start_ms) if (start_ms is not None and end_ms is not None) else None,
                "input_tokens": inp,
                "output_tokens": out,
                "cache_read_tokens": cr,
                "cache_write_tokens": cw,
                "cache_hit_pct": round(cr / prompt_tok * 100, 1) if prompt_tok > 0 else None,
                "cost_usd": matched_cost,
            })
        return rounds

    # Fallback: build per-call rows directly from `ai_usage` timestamps aligned
    # against turn start / previous tool end boundaries.
    boundaries = []
    for turn in turns:
        boundaries.append(turn.started * 1000)
        for step in turn.steps:
            if step.kind == "tool":
                boundaries.append(step.ended * 1000)
    boundaries.sort()

    rounds = []
    prev_end_ms = turns[0].started * 1000 if turns else None
    for idx, row in enumerate(usage_rows, 1):
        end_ms = iso_ms(row.get("created_at"))
        # Estimate start_ms from the latest step/turn boundary before end_ms (and >= prev_end_ms).
        start_ms = prev_end_ms
        if end_ms is not None:
            prior = [b for b in boundaries if b <= end_ms and (prev_end_ms is None or b >= prev_end_ms - 500)]
            if prior:
                start_ms = prior[-1]
            # Clamp start_ms within the turn that contains end_ms.
            for turn in turns:
                t_start = turn.started * 1000
                t_end = turn.bound * 1000 + 2000
                if t_start <= end_ms <= t_end:
                    if start_ms is None or start_ms < t_start:
                        start_ms = t_start
                    break
        duration_ms = max(end_ms - start_ms, 0) if (start_ms is not None and end_ms is not None) else None
        inp = int(_num(row.get("input_tokens")))
        out = int(_num(row.get("output_tokens")))
        cr = int(_num(row.get("cache_read_input_tokens", row.get("cache_read_tokens"))))
        cw = int(_num(row.get("cache_write_input_tokens", row.get("cache_write_tokens"))))
        prompt_tok = inp + cr + cw
        rounds.append({
            "n": idx,
            "source": "usage",
            "model": row.get("model"),
            "start_ms": start_ms,
            "end_ms": end_ms,
            "duration_ms": duration_ms,
            "input_tokens": inp,
            "output_tokens": out,
            "cache_read_tokens": cr,
            "cache_write_tokens": cw,
            "cache_hit_pct": round(cr / prompt_tok * 100, 1) if prompt_tok > 0 else None,
            "cost_usd": round(float(_num(row["total"])), 6) if row.get("total") is not None else None,
        })
        if end_ms is not None:
            prev_end_ms = end_ms
    return rounds


def analyze(export):
    """Compute rolled-up stats, unified timeline bounds, and parent/child linkages."""
    session = export.get("session") or {}
    parent_frames = export.get("frames") or []
    parent_spans = export.get("spans") or {}
    parent_turns = markdown_export.parse(parent_frames, parent_spans.get("tools"))
    parent_totals = markdown_export.Totals(parent_turns)
    parent_usage = summarize_usage(
        export.get("usage"), parent_spans, configured_model=session.get("model")
    )
    raw_children = export.get("subagents") or []
    child_ids = {
        (child.get("session") or {}).get("id")
        for child in raw_children
        if (child.get("session") or {}).get("id")
    }
    wakeups = extract_wakeups(parent_frames, export.get("notifications"), child_ids=child_ids)
    parent_calls = extract_parent_subagent_calls(parent_frames)

    # Shared clock origin: parent's first prompt, else earliest frame / created_at.
    origin_times = []
    if parent_turns:
        origin_times.append(parent_turns[0].started * 1000)
    elif parent_frames:
        first_ms = iso_ms(parent_frames[0].get("t"))
        if first_ms is not None:
            origin_times.append(first_ms)
    created_ms = iso_ms(session.get("created_at"))
    if not origin_times and created_ms is not None:
        origin_times.append(created_ms)
    origin_ms = min(origin_times) if origin_times else 0.0

    end_times = [origin_ms]
    if parent_turns:
        end_times.append(max(turn.bound * 1000 for turn in parent_turns))
    elif parent_frames:
        last_ms = iso_ms(parent_frames[-1].get("t"))
        if last_ms is not None:
            end_times.append(last_ms)

    children = []
    for index, child in enumerate(raw_children, 1):
        csession = child.get("session") or {}
        cid = csession.get("id")
        cframes = child.get("frames") or []
        cspans = child.get("spans") or {}
        cturns = markdown_export.parse(cframes, cspans.get("tools"))
        ctotals = markdown_export.Totals(cturns)
        cusage = summarize_usage(
            child.get("usage"), cspans, configured_model=csession.get("model")
        )

        linked_calls = [c for c in parent_calls if c.get("run_id") == cid]
        delegate_call = next((c for c in linked_calls if c["tool"] == "Delegate"), None)
        message_calls = [c for c in linked_calls if c["tool"] == "MessageRun"]
        read_calls = [c for c in linked_calls if c["tool"] == "ReadRun"]
        stop_calls = [c for c in linked_calls if c["tool"] == "StopRun"]

        child_wakeups = [
            item
            for turn_num in sorted(wakeups)
            for item in wakeups[turn_num]
            if item.get("run_id") == cid
        ]
        notif_statuses = [item["status"] for item in child_wakeups if item.get("status")]
        status = infer_child_status(child, cturns, notif_statuses, bool(stop_calls))

        # Child start/end on the shared clock. Use created_at only as a fallback
        # when no turns, frames, or Delegate call exist so pre-warmed pool sessions
        # never pull the waterfall origin backward.
        start_times = []
        if cturns:
            start_times.append(cturns[0].started * 1000)
        elif cframes:
            f0 = iso_ms(cframes[0].get("t"))
            if f0 is not None:
                start_times.append(f0)
        if delegate_call and delegate_call.get("start_ms") is not None:
            start_times.append(delegate_call["start_ms"])
        c_created = iso_ms(csession.get("created_at"))
        if not start_times and c_created is not None:
            start_times.append(c_created)
        start_ms = min(start_times) if start_times else origin_ms

        child_end_times = [start_ms]
        if cturns:
            child_end_times.append(max(t.bound * 1000 for t in cturns))
        elif cframes:
            flast = iso_ms(cframes[-1].get("t"))
            if flast is not None:
                child_end_times.append(flast)
        c_mod = iso_ms(csession.get("modified_at"))
        if not cturns and c_mod is not None:
            child_end_times.append(c_mod)
        end_ms = max(child_end_times)

        origin_ms = min(origin_ms, start_ms)
        end_times.append(end_ms)

        configured_model = csession.get("model") or (delegate_call.get("model") if delegate_call else None)
        resolved_model = cusage["resolved_model"] or configured_model
        model_label = short_model_name(resolved_model)

        rounds = build_llm_rounds(child, cturns)
        children.append({
            "index": index,
            "id": cid,
            "title": csession.get("name") or (delegate_call.get("title") if delegate_call else None) or f"Subagent {index}",
            "model": configured_model,
            "resolved_model": resolved_model,
            "model_label": model_label,
            "status": status,
            "start_ms": start_ms,
            "end_ms": end_ms,
            "duration_ms": max(end_ms - start_ms, 0),
            "active_ms": round(ctotals.wall * 1000, 1),
            "turns": ctotals.turns,
            "tool_calls": ctotals.tool_calls,
            "failed_tools": ctotals.failed,
            "code_runs": ctotals.code_runs,
            "usage": cusage,
            "delegate_call": delegate_call,
            "message_calls": message_calls,
            "read_calls": read_calls,
            "stop_calls": stop_calls,
            "wakeup_turns": sorted({item["turn"] for item in child_wakeups}),
            "rounds": rounds,
        })

    # Recompute offset_ms now that origin_ms is final.
    for child_info in children:
        child_info["offset_ms"] = max(child_info["start_ms"] - origin_ms, 0)

    end_ms = max(end_times)
    wall_clock_ms = max(end_ms - origin_ms, 0)

    sub_usage = combine_usage([child["usage"] for child in children]) if children else combine_usage([])
    combined_usage = combine_usage([parent_usage, sub_usage]) if children else combine_usage([parent_usage])

    parent_active_ms = round(parent_totals.wall * 1000, 1)
    sub_active_ms = round(sum(child["active_ms"] for child in children), 1)
    combined_active_ms = round(parent_active_ms + sub_active_ms, 1)
    parallelism = round(combined_active_ms / wall_clock_ms, 2) if wall_clock_ms > 0 else 1.0

    status_counts = {"completed": 0, "running": 0, "stopped": 0, "failed": 0}
    for child in children:
        if child["status"] in status_counts:
            status_counts[child["status"]] += 1

    return {
        "has_subagents": bool(children),
        "origin_ms": origin_ms,
        "end_ms": end_ms,
        "wall_clock_ms": wall_clock_ms,
        "parallelism": parallelism,
        "parent": {
            "id": session.get("id"),
            "model": session.get("model"),
            "resolved_model": parent_usage["resolved_model"] or session.get("model"),
            "model_label": short_model_name(parent_usage["resolved_model"] or session.get("model")),
            "turns": parent_totals.turns,
            "tool_calls": parent_totals.tool_calls,
            "failed_tools": parent_totals.failed,
            "active_ms": parent_active_ms,
            "usage": parent_usage,
            "wakeups": {str(k): v for k, v in wakeups.items()},
            "subagent_calls": parent_calls,
        },
        "subagents": {
            "count": len(children),
            **status_counts,
            "turns": sum(c["turns"] for c in children),
            "tool_calls": sum(c["tool_calls"] for c in children),
            "failed_tools": sum(c["failed_tools"] for c in children),
            "active_ms": sub_active_ms,
            "usage": sub_usage,
        },
        "combined": {
            "turns": parent_totals.turns + sum(c["turns"] for c in children),
            "tool_calls": parent_totals.tool_calls + sum(c["tool_calls"] for c in children),
            "failed_tools": parent_totals.failed + sum(c["failed_tools"] for c in children),
            "active_ms": combined_active_ms,
            "wall_clock_ms": wall_clock_ms,
            "usage": combined_usage,
        },
        "children": children,
    }
