// Subagent dashboard: rolled-up summary, unified shared-clock waterfall with
// SVG causal connectors, reactive wakeup rendering, and inline child drilldown.

const STATUS_LABELS = { completed: 'Done', running: 'Running', stopped: 'Stopped', failed: 'Failed' };
let activeChildId = null;
let childRenderCache = new Map();
let waterfallRef = null;

function fmtCost(usd) {
  if (usd == null || Number.isNaN(usd)) return '–';
  if (usd === 0) return '$0.00';
  if (usd < 0.01) return `$${usd.toFixed(4)}`;
  return `$${usd.toFixed(2)}`;
}

function fmtTokens(n) {
  if (n == null || Number.isNaN(n)) return '–';
  const v = Math.round(n);
  if (v >= 1_000_000) return `${(v / 1_000_000).toFixed(2)}M`;
  if (v >= 10_000) return `${(v / 1_000).toFixed(0)}k`;
  if (v >= 1_000) return `${(v / 1_000).toFixed(1)}k`;
  return v.toLocaleString();
}

function fmtPct(v) {
  return v == null || Number.isNaN(v) ? '–' : `${Math.round(v)}%`;
}

function modelTone(model) {
  const m = String(model || '').toLowerCase();
  if (m.includes('opus')) return 'model-opus';
  if (m.includes('sonnet')) return 'model-sonnet';
  if (m.includes('hydrogen') || m.includes('gemini')) return m.includes('flash') || m.includes('neon') ? 'model-flash' : 'model-gemini';
  if (m.includes('flash') || m.includes('neon') || m.includes('haiku')) return 'model-flash';
  return 'model-other';
}

function modelBadgeHtml(label, configured, resolved) {
  const isAuto = configured === 'auto' && resolved && resolved !== 'auto';
  const title = isAuto ? `configured: auto → resolved: ${resolved}` : (resolved || configured || label || '');
  return `<span class="model-badge ${modelTone(resolved || label)}" title="${esc(title)}">${esc(label || resolved || 'unknown')}${isAuto ? ' <span class="auto-hint">auto</span>' : ''}</span>`;
}

function statusBadgeHtml(status) {
  const key = Object.hasOwn(STATUS_LABELS, status) ? status : 'completed';
  return `<span class="st-badge ${key}">${STATUS_LABELS[key]}</span>`;
}

function getSubagentSummary() {
  return DATA.subagent_summary || null;
}

function getChildById(id) {
  const sum = getSubagentSummary();
  if (!sum || !id) return null;
  const info = (sum.children || []).find(c => c.id === id);
  const raw = (DATA.subagents || []).find(c => c.session?.id === id);
  return info ? { info, raw } : null;
}

function getTurnWakeups(turnNum) {
  const sum = getSubagentSummary();
  return sum?.parent?.wakeups?.[String(turnNum)] || [];
}

function renderSubagentHeaderStats(turns) {
  const sum = getSubagentSummary();
  if (!sum) return false;
  const statsEl = document.getElementById('stats');
  if (!sum.has_subagents) {
    // Classic single-session view: append subtle cost/token pill only if usage exists.
    const u = sum.parent?.usage;
    if (u && (u.has_cost || u.total_tokens > 0)) {
      const parts = [];
      if (u.has_cost) parts.push(`<b>${fmtCost(u.cost_usd)}</b>`);
      if (u.total_tokens > 0) parts.push(`${fmtTokens(u.total_tokens)} tok`);
      if (u.cache_hit_pct != null) parts.push(`${fmtPct(u.cache_hit_pct)} cache`);
      statsEl.append(el('div', { class: 'stat' }, parts.join(' · ')));
    }
    return false;
  }

  const comb = sum.combined;
  const par = sum.parent;
  const sub = sum.subagents;
  const pills = [];

  if (comb.usage.has_cost) {
    pills.push(`<div class="stat stat-combined"><b>${fmtCost(comb.usage.cost_usd)}</b> combined<span class="sub">${fmtTokens(comb.usage.total_tokens)} tok · ${fmtPct(comb.usage.cache_hit_pct)} cache</span></div>`);
  } else if (comb.usage.total_tokens > 0) {
    pills.push(`<div class="stat stat-combined"><b>${fmtTokens(comb.usage.total_tokens)}</b> tokens<span class="sub">${fmtPct(comb.usage.cache_hit_pct)} cache</span></div>`);
  }

  pills.push(`<div class="stat"><b>${secs(sum.wall_clock_ms)}</b> wall clock${sum.parallelism > 1.05 ? `<span class="sub">${sum.parallelism.toFixed(1)}× parallel</span>` : ''}</div>`);
  pills.push(`<div class="stat stat-parent"><b>Parent</b> ${par.usage.has_cost ? fmtCost(par.usage.cost_usd) + ' · ' : ''}${par.turns} turns · ${par.tool_calls} tools</div>`);
  pills.push(`<div class="stat stat-subagents"><b>Subagents</b> ${sub.count} runs${sub.usage.has_cost ? ' · ' + fmtCost(sub.usage.cost_usd) : ''} · ${sub.tool_calls} tools${sub.usage.cache_hit_pct != null ? ' · ' + fmtPct(sub.usage.cache_hit_pct) + ' cache' : ''}</div>`);

  if (comb.failed_tools > 0) {
    pills.push(`<div class="stat"><b style="color:var(--fail)">${comb.failed_tools}</b> failed tools</div>`);
  }
  if (DATA.turn_context?.length) {
    const warns = turns.reduce((a, t) => a + t.flags.filter(f => f.level === 'warn').length, 0);
    if (warns > 0) pills.push(`<div class="stat"><b>${warns}</b> warning flags</div>`);
  }

  statsEl.innerHTML = pills.join('');
  return true;
}

function renderSubagentSidebar(nav, turns) {
  const sum = getSubagentSummary();
  if (!sum?.has_subagents) return;
  nav.append(el('div', { class: 'nav-section' }, 'Subagent Waterfall'));
  const overviewLink = el('a', { href: '#subagent-panel' }, `<span class="n">Overview</span><span class="d">${secs(sum.wall_clock_ms)}</span><span class="p">${sum.subagents.count} runs${sum.combined.usage.has_cost ? ' · ' + fmtCost(sum.combined.usage.cost_usd) : ''}</span>`);
  nav.append(overviewLink);

  for (const child of sum.children) {
    const link = el('a', { href: '#subagent-drilldown', class: 'nav-subagent', 'data-child-id': child.id },
      `<span class="n"><span class="st-dot ${esc(child.status)}"></span>${esc(child.title)}</span>` +
      `<span class="d">${secs(child.duration_ms)}</span>` +
      `<span class="p">${esc(child.model_label)} · ${child.tool_calls} tools${child.usage.has_cost ? ' · ' + fmtCost(child.usage.cost_usd) : ''}</span>`);
    link.onclick = e => {
      e.preventDefault();
      openChildDrilldown(child.id, true);
    };
    nav.append(link);
  }
  nav.append(el('div', { class: 'nav-section' }, `Parent Turns (${turns.length})`));
}

function rollupCardHtml(title, badge, usage, statsLine, sharePct, isCombined) {
  const big = usage.has_cost ? fmtCost(usage.cost_usd) : (usage.total_tokens > 0 ? fmtTokens(usage.total_tokens) + ' tok' : '–');
  const share = sharePct != null ? `<span class="share">${Math.round(sharePct)}% of cost</span>` : '';
  const cacheW = usage.cache_hit_pct != null ? Math.min(Math.max(usage.cache_hit_pct, 0), 100) : 0;
  return `<div class="rollup-card ${isCombined ? 'is-combined' : ''}">` +
    `<div class="rc-head"><span>${esc(title)}</span><span>${badge}</span></div>` +
    `<div class="rc-big">${big}${share}</div>` +
    `<div class="rc-row">${statsLine}</div>` +
    `<div class="rc-row"><span>in <b>${fmtTokens(usage.input_tokens)}</b></span><span>cache r <b>${fmtTokens(usage.cache_read_tokens)}</b></span>` +
    `<span>cache w <b>${fmtTokens(usage.cache_write_tokens)}</b></span><span>out <b>${fmtTokens(usage.output_tokens)}</b></span></div>` +
    (usage.cache_hit_pct != null
      ? `<div class="cache-meter" title="Cache read hit rate: ${usage.cache_hit_pct}%"><i style="width:${cacheW}%"></i></div>`
      : '') +
    `</div>`;
}

function chooseAxisStep(wallSec) {
  const choices = [1, 2, 5, 10, 15, 20, 30, 45, 60, 120, 300, 600, 1200, 1800];
  return choices.find(s => wallSec / s <= 8) || 3600;
}

function fmtAxisTick(s) {
  if (s === 0) return '0s';
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60), rem = Math.round(s % 60);
  return rem ? `${m}m${rem}s` : `${m}m`;
}

function renderSubagentDashboard(main, parentTurns) {
  const sum = getSubagentSummary();
  if (!sum?.has_subagents) return;

  const panel = el('section', { class: 'subagent-panel', id: 'subagent-panel' });

  // 1. Panel Header
  const stSummary = [
    sum.subagents.completed && `${sum.subagents.completed} done`,
    sum.subagents.running && `${sum.subagents.running} running`,
    sum.subagents.stopped && `${sum.subagents.stopped} stopped`,
    sum.subagents.failed && `${sum.subagents.failed} failed`,
  ].filter(Boolean).join(' · ');

  panel.append(el('div', { class: 'subagent-head' },
    `<h2>Subagent Orchestration <span class="pill-tag">${sum.subagents.count} subagent${sum.subagents.count === 1 ? '' : 's'} · ${esc(stSummary)}</span></h2>` +
    `<div class="right-meta"><span>Wall clock <b>${secs(sum.wall_clock_ms)}</b></span>` +
    `<span>Total active <b>${secs(sum.combined.active_ms)}</b></span>` +
    (sum.parallelism > 1.05 ? `<span class="pill-tag parallel">${sum.parallelism.toFixed(1)}× parallel</span>` : '') +
    `</div>`));

  // 2. Rolled-up Cost / Tokens / Cache Cards
  const combCost = sum.combined.usage.cost_usd || 0;
  const parentShare = combCost > 0 && sum.parent.usage.cost_usd != null ? (sum.parent.usage.cost_usd / combCost * 100) : null;
  const subShare = combCost > 0 && sum.subagents.usage.cost_usd != null ? (sum.subagents.usage.cost_usd / combCost * 100) : null;
  const rollupGrid = el('div', { class: 'rollup-grid' },
    rollupCardHtml(
      'Combined Total',
      `${fmtPct(sum.combined.usage.cache_hit_pct)} cache hit`,
      sum.combined.usage,
      `<span><b>${secs(sum.wall_clock_ms)}</b> wall</span><span><b>${sum.combined.turns}</b> turns</span><span><b>${sum.combined.tool_calls}</b> tools</span>`,
      null,
      true,
    ) +
    rollupCardHtml(
      'Parent Session',
      modelBadgeHtml(sum.parent.model_label, sum.parent.model, sum.parent.resolved_model),
      sum.parent.usage,
      `<span><b>${sum.parent.turns}</b> turns</span><span><b>${sum.parent.tool_calls}</b> tools</span><span><b>${secs(sum.parent.active_ms)}</b> active</span>`,
      parentShare,
      false,
    ) +
    rollupCardHtml(
      `Subagents (${sum.subagents.count})`,
      `${fmtPct(sum.subagents.usage.cache_hit_pct)} cache hit`,
      sum.subagents.usage,
      `<span><b>${sum.subagents.turns}</b> turns</span><span><b>${sum.subagents.tool_calls}</b> tools</span><span><b>${secs(sum.subagents.active_ms)}</b> active</span>`,
      subShare,
      false,
    ));
  panel.append(rollupGrid);

  // 3. Unified Time-Axis Swimlane Waterfall
  const originMs = sum.origin_ms;
  const wallMs = Math.max(sum.wall_clock_ms, 1000);
  const pct = tMs => Math.min(Math.max((tMs - originMs) / wallMs * 100, 0), 100);
  const widthPct = (a, b) => Math.max((Math.max(b, a) - a) / wallMs * 100, 0.45);

  const wfWrap = el('div', { class: 'wf-wrap' });

  // Axis ruler
  const stepSec = chooseAxisStep(wallMs / 1000);
  const ticks = [0];
  for (let s = stepSec; s * 1000 < wallMs - stepSec * 250; s += stepSec) ticks.push(s);
  const ruler = el('div', { class: 'wf-ruler' });
  const gridlines = el('div', { class: 'wf-gridlines' });
  for (const s of ticks) {
    const left = (s * 1000 / wallMs * 100).toFixed(3);
    ruler.append(el('span', { class: `wf-tick${s === 0 ? ' first' : ''}`, style: `left:${left}%` }, fmtAxisTick(s)));
    if (s > 0) gridlines.append(el('i', { style: `left:${left}%` }));
  }
  ruler.append(el('span', { class: 'wf-tick last', style: 'left:100%' }, fmtAxisTick(Math.round(wallMs / 1000))));
  const axis = el('div', { class: 'wf-axis' }, `<div class="wf-axis-label">Lane · Click any subagent to inspect</div>`);
  axis.append(ruler);
  wfWrap.append(axis);

  const wfBody = el('div', { class: 'wf-body' });
  wfBody.append(gridlines);
  const svgLinks = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svgLinks.setAttribute('class', 'wf-links');
  wfBody.append(svgLinks);

  // Lane 0: Parent Session
  const parentLane = el('div', { class: 'wf-lane wf-parent' });
  parentLane.append(el('div', { class: 'wf-info' },
    `<div class="wf-title-row"><span class="wf-name">Parent Session</span>${modelBadgeHtml(sum.parent.model_label, sum.parent.model, sum.parent.resolved_model)}</div>` +
    `<div class="wf-meta-row"><span>${sum.parent.turns} turns</span><span>· ${sum.parent.tool_calls} tools</span>` +
    (sum.parent.usage.has_cost ? `<span>· ${fmtCost(sum.parent.usage.cost_usd)}</span>` : '') +
    `<span>· ${secs(sum.parent.active_ms)} active</span></div>`));

  const parentTrack = el('div', { class: 'wf-track' });
  const parentTurnEls = new Map();
  for (const turn of parentTurns) {
    const wakeups = getTurnWakeups(turn.n);
    const isWakeup = wakeups.length > 0;
    const left = pct(turn.start), w = widthPct(turn.start, turn.end);
    const wakeupTitles = wakeups.map(wk => wk.title || wk.run_id?.slice(0, 8)).filter(Boolean).join(', ');
    const titleTip = `Turn ${turn.n}${isWakeup ? ' · Reactive Wakeup (' + wakeupTitles + ')' : ''} · +${secs(turn.start - originMs)} → +${secs(turn.end - originMs)} (${secs(turn.totalMs)}) · ${turn.tools.length} tools`;
    const bar = el('div', {
      class: `wf-pturn${isWakeup ? ' is-wakeup' : ''}`,
      title: titleTip,
      'data-turn': String(turn.n),
      style: `left:${left.toFixed(3)}%;width:${w.toFixed(3)}%`,
    });
    const tSpan = Math.max(turn.end - turn.start, 1);
    for (const tool of turn.tools) {
      const tLeft = Math.max((tool.start - turn.start) / tSpan * 100, 0);
      const tW = Math.max((tool.end - tool.start) / tSpan * 100, 3);
      const cls = tool.name === 'Delegate' ? 'delegate' : tool.name === 'MessageRun' ? 'message' : (tool.status === 'failed' || tool.softFail) ? 'fail' : 'seg-tool';
      bar.append(el('i', { class: `sub-seg ${cls}`, style: `left:${tLeft.toFixed(2)}%;width:${Math.min(tW, 100 - tLeft).toFixed(2)}%` }));
    }
    if (isWakeup && w >= 4.6) {
      bar.append(el('span', { class: 'wf-pturn-label' }, `⚡ T${turn.n}`));
    } else if (isWakeup && w >= 1.2) {
      bar.append(el('span', { class: 'wf-pturn-label' }, '⚡'));
    } else if (!isWakeup && w >= 3.6) {
      bar.append(el('span', { class: 'wf-pturn-label' }, `T${turn.n}`));
    }
    bar.onclick = () => {
      const target = document.getElementById(`turn-${turn.n}`);
      if (target) {
        target.scrollIntoView({ behavior: 'smooth', block: 'start' });
        target.classList.remove('flash'); void target.offsetWidth; target.classList.add('flash');
      }
    };
    if (isWakeup) {
      const linkedIds = [...new Set(wakeups.map(wk => wk.run_id).filter(Boolean))];
      bar.onmouseenter = () => highlightLinks(linkedIds);
      bar.onmouseleave = () => clearHighlightLinks();
    }
    parentTrack.append(bar);
    parentTurnEls.set(turn.n, bar);
  }
  parentLane.append(parentTrack);
  wfBody.append(parentLane);

  // Lanes 1..K: Child Subagents
  const childTracks = new Map();
  const childLaneEls = new Map();
  const childTurnsById = new Map();

  for (const child of sum.children) {
    const raw = (DATA.subagents || []).find(c => c.session?.id === child.id);
    const cTurns = raw ? buildTurns(raw.frames || [], raw.spans || null, null, `sub-${child.index}-`) : [];
    childTurnsById.set(child.id, cTurns);

    const lane = el('div', { class: 'wf-lane wf-child', 'data-child-id': child.id });
    const metaParts = [
      modelBadgeHtml(child.model_label, child.model, child.resolved_model),
      `<span>${secs(child.duration_ms)}</span>`,
      `<span>${child.tool_calls}t</span>`,
      child.usage.has_cost ? `<span>${fmtCost(child.usage.cost_usd)}</span>` : '',
      child.usage.cache_hit_pct != null ? `<span>${fmtPct(child.usage.cache_hit_pct)} cache</span>` : '',
    ].filter(Boolean).join('');

    lane.append(el('div', { class: 'wf-info' },
      `<div class="wf-title-row"><span class="wf-name" title="${esc(child.title)}">${esc(child.title)}</span>${statusBadgeHtml(child.status)}</div>` +
      `<div class="wf-meta-row">${metaParts}</div>`));

    const track = el('div', { class: 'wf-track' });

    // If child has multiple turns (e.g. via MessageRun), draw a subtle dashed idle line spanning between them.
    if (cTurns.length > 1) {
      const spanLeft = pct(child.start_ms), spanRight = pct(child.end_ms);
      track.append(el('div', {
        class: 'wf-span-idle',
        style: `left:${spanLeft.toFixed(3)}%;width:${Math.max(spanRight - spanLeft, 0.5).toFixed(3)}%`,
      }));
    }

    if (cTurns.length > 0) {
      for (const ct of cTurns) {
        const left = pct(ct.start), w = widthPct(ct.start, ct.end);
        const ctSpan = Math.max(ct.end - ct.start, 1);
        const turnBar = el('div', {
          class: `wf-cturn st-${esc(child.status)}`,
          title: `${child.title} · Turn ${ct.n} · +${secs(ct.start - originMs)} → +${secs(ct.end - originMs)} (${secs(ct.totalMs)}) · ${ct.tools.length} tools`,
          style: `left:${left.toFixed(3)}%;width:${w.toFixed(3)}%`,
        });
        // Base LLM tint + tool & message sub-segments
        turnBar.append(el('i', { class: 'c-seg llm', style: 'left:0;width:100%' }));
        for (const item of ct.items) {
          if (item.kind === 'tool') {
            const sLeft = Math.max((item.start - ct.start) / ctSpan * 100, 0);
            const sW = Math.max((item.end - item.start) / ctSpan * 100, 0.8);
            const failCls = item.status === 'failed' ? 'failed' : item.softFail ? 'soft' : '';
            turnBar.append(el('i', { class: `c-seg seg-tool ${failCls}`, style: `left:${sLeft.toFixed(2)}%;width:${Math.min(sW, 100 - sLeft).toFixed(2)}%` }));
          } else if (item.kind === 'message') {
            const sLeft = Math.max((item.start - ct.start) / ctSpan * 100, 0);
            const sW = Math.max((item.end - item.start) / ctSpan * 100, 0.6);
            turnBar.append(el('i', { class: 'c-seg msg', style: `left:${sLeft.toFixed(2)}%;width:${Math.min(sW, 100 - sLeft).toFixed(2)}%` }));
          }
        }
        track.append(turnBar);
      }
    } else {
      const left = pct(child.start_ms), w = widthPct(child.start_ms, child.end_ms);
      track.append(el('div', {
        class: `wf-cturn st-${esc(child.status)}`,
        style: `left:${left.toFixed(3)}%;width:${w.toFixed(3)}%`,
      }));
    }

    // Inline bar metric tag positioned only in open track whitespace (never over tool segments).
    const startPct = pct(child.start_ms);
    const endPct = Math.min(pct(child.end_ms), 100);
    const tagText = `${secs(child.duration_ms)}${child.tool_calls ? ` · ${child.tool_calls}t` : ''}${child.usage.has_cost ? ` · ${fmtCost(child.usage.cost_usd)}` : ''}`;
    if (endPct <= 74 || startPct >= 26) {
      const tag = el('span', { class: 'wf-bar-tag' }, esc(tagText));
      if (endPct <= 74) tag.style.left = `calc(${endPct.toFixed(3)}% + 4px)`;
      else tag.style.right = `calc(${(100 - startPct).toFixed(3)}% + 4px)`;
      track.append(tag);
    }

    lane.append(track);
    lane.onclick = () => openChildDrilldown(child.id, false);
    lane.onmouseenter = () => highlightLinks([child.id]);
    lane.onmouseleave = () => clearHighlightLinks();
    wfBody.append(lane);
    childTracks.set(child.id, track);
    childLaneEls.set(child.id, lane);
  }

  wfWrap.append(wfBody);
  wfWrap.append(el('div', { class: 'wf-legend' },
    `<span><i class="sw" style="background:var(--msg-soft);border:1px solid var(--msg)"></i>Parent turn</span>` +
    `<span><i class="sw" style="background:var(--wakeup-soft);border:1px solid var(--wakeup-border)"></i>⚡ Reactive wakeup</span>` +
    `<span><i class="sw" style="background:var(--model);opacity:.6"></i>LLM / thinking</span>` +
    `<span><i class="sw" style="background:var(--tool)"></i>Tool call</span>` +
    `<span><i class="sw" style="background:var(--fail)"></i>Failed tool</span>` +
    `<span><i class="sw" style="background:var(--msg);opacity:.65"></i>Reply stream</span>` +
    `<span style="color:var(--link-delegate)"><i class="ln"></i>Delegate → start</span>` +
    `<span style="color:var(--link-message)"><i class="ln dash"></i>MessageRun</span>` +
    `<span style="color:var(--link-wakeup)"><i class="ln"></i>Finish → wakeup</span>`));
  panel.append(wfWrap);

  // 4. Inline Child Trace Drilldown Container
  const drilldown = el('div', { class: 'subagent-drilldown hidden', id: 'subagent-drilldown' });
  panel.append(drilldown);

  main.prepend(panel);

  waterfallRef = { sum, wfBody, svgLinks, parentTrack, parentTurnEls, childTracks, childLaneEls, childTurnsById, drilldown };

  const redraw = () => requestAnimationFrame(drawWaterfallLinks);
  redraw();
  window.addEventListener('resize', redraw);
  if (window.ResizeObserver) new ResizeObserver(redraw).observe(wfBody);
}

function drawWaterfallLinks() {
  if (!waterfallRef) return;
  const { sum, wfBody, svgLinks, parentTrack, childTracks, childTurnsById } = waterfallRef;
  const bodyRect = wfBody.getBoundingClientRect();
  const pRect = parentTrack.getBoundingClientRect();
  if (!bodyRect.width || !pRect.width) return;

  const originMs = sum.origin_ms;
  const wallMs = Math.max(sum.wall_clock_ms, 1000);
  const trackLeft = pRect.left - bodyRect.left;
  const trackWidth = pRect.width;
  const xAt = ms => trackLeft + Math.min(Math.max((ms - originMs) / wallMs, 0), 1) * trackWidth;
  const parentBottomY = pRect.bottom - bodyRect.top - 4;

  const ns = 'http://www.w3.org/2000/svg';
  svgLinks.innerHTML = '';

  const addCurve = (x1, y1, x2, y2, cls, childId) => {
    const midY = y1 + (y2 - y1) * 0.55;
    const path = document.createElementNS(ns, 'path');
    path.setAttribute('d', `M ${x1.toFixed(1)} ${y1.toFixed(1)} C ${x1.toFixed(1)} ${midY.toFixed(1)}, ${x2.toFixed(1)} ${midY.toFixed(1)}, ${x2.toFixed(1)} ${y2.toFixed(1)}`);
    path.setAttribute('class', cls);
    path.dataset.childId = childId;
    svgLinks.append(path);
    for (const [cx, cy] of [[x1, y1], [x2, y2]]) {
      const dot = document.createElementNS(ns, 'circle');
      dot.setAttribute('cx', cx.toFixed(1));
      dot.setAttribute('cy', cy.toFixed(1));
      dot.setAttribute('r', '2.7');
      dot.setAttribute('class', cls);
      dot.dataset.childId = childId;
      svgLinks.append(dot);
    }
  };

  for (const child of sum.children) {
    const cTrack = childTracks.get(child.id);
    if (!cTrack) continue;
    const cRect = cTrack.getBoundingClientRect();
    const childTopY = cRect.top - bodyRect.top + 5;

    // 1. Delegate call -> Child start
    if (child.delegate_call?.start_ms != null) {
      addCurve(xAt(child.delegate_call.start_ms), parentBottomY, xAt(child.start_ms), childTopY, 'link-delegate', child.id);
    }

    // 2. MessageRun calls -> Child subsequent turn starts
    const cTurns = childTurnsById.get(child.id) || [];
    for (let i = 0; i < (child.message_calls || []).length; i++) {
      const mCall = child.message_calls[i];
      const targetTurn = cTurns[i + 1];
      if (mCall?.start_ms != null) {
        const targetX = targetTurn ? xAt(targetTurn.start) : xAt(mCall.end_ms || mCall.start_ms);
        addCurve(xAt(mCall.start_ms), parentBottomY, targetX, childTopY, 'link-message', child.id);
      }
    }

    // 3. Child finish -> Parent Reactive Wakeup turn start
    const wakeups = sum.parent.wakeups || {};
    for (const turnNum of (child.wakeup_turns || [])) {
      const items = wakeups[String(turnNum)] || [];
      const match = items.find(item => item.run_id === child.id);
      if (!match || match.turn_ms == null) continue;
      // Match the child turn that finished just before this wakeup.
      const finishedTurn = [...cTurns].reverse().find(ct => ct.end <= match.turn_ms + 2000) || cTurns[cTurns.length - 1];
      const fromMs = finishedTurn ? finishedTurn.end : child.end_ms;
      addCurve(xAt(fromMs), childTopY, xAt(match.turn_ms), parentBottomY, 'link-wakeup', child.id);
    }
  }
}

function highlightLinks(childIds) {
  if (!waterfallRef || !childIds?.length) return;
  const { wfBody, svgLinks, sum, parentTurnEls, childLaneEls } = waterfallRef;
  const set = new Set(childIds);
  wfBody.classList.add('has-hover');
  svgLinks.querySelectorAll('[data-child-id]').forEach(n => n.classList.toggle('lit', set.has(n.dataset.childId)));
  childLaneEls.forEach((elNode, id) => elNode.classList.toggle('lit', set.has(id)));
  const linkedTurns = new Set();
  for (const c of sum.children) {
    if (!set.has(c.id)) continue;
    if (c.delegate_call?.turn) linkedTurns.add(c.delegate_call.turn);
    for (const m of (c.message_calls || [])) if (m.turn) linkedTurns.add(m.turn);
    for (const t of (c.wakeup_turns || [])) linkedTurns.add(t);
  }
  parentTurnEls.forEach((bar, turnNum) => bar.classList.toggle('lit', linkedTurns.has(turnNum)));
}

function clearHighlightLinks() {
  if (!waterfallRef) return;
  const { wfBody, svgLinks, parentTurnEls, childLaneEls } = waterfallRef;
  wfBody.classList.remove('has-hover');
  svgLinks.querySelectorAll('.lit').forEach(n => n.classList.remove('lit'));
  childLaneEls.forEach(n => n.classList.remove('lit'));
  parentTurnEls.forEach(n => n.classList.remove('lit'));
}

function detectChildBottlenecks(childInfo, childTurns) {
  const notes = [];
  const rounds = childInfo.rounds || [];
  if (rounds.length) {
    const slowest = [...rounds].filter(r => r.duration_ms != null).sort((a, b) => b.duration_ms - a.duration_ms)[0];
    if (slowest && slowest.duration_ms >= 15000) {
      notes.push(`Slowest LLM round: <b>#${slowest.n}</b> took <b>${secs(slowest.duration_ms)}</b> generating <b>${(slowest.output_tokens || 0).toLocaleString()}</b> output tokens${slowest.cost_usd != null ? ` (${fmtCost(slowest.cost_usd)})` : ''}`);
    }
    const maxOut = [...rounds].sort((a, b) => (b.output_tokens || 0) - (a.output_tokens || 0))[0];
    if (maxOut && maxOut.output_tokens >= 3000 && (!slowest || maxOut.n !== slowest.n)) {
      notes.push(`Largest generation: <b>#${maxOut.n}</b> wrote <b>${maxOut.output_tokens.toLocaleString()}</b> output tokens`);
    }
  }
  const codeRuns = childTurns.flatMap(t => t.tools).filter(t => t.name === 'ExecuteCode').length;
  if (codeRuns >= 3) {
    notes.push(`<b>${codeRuns} ExecuteCode</b> runs in sequence`);
  }
  if (childInfo.status === 'stopped') {
    notes.push(`Run was <b>stopped / cancelled</b> after <b>${secs(childInfo.duration_ms)}</b>`);
  } else if (childInfo.status === 'failed') {
    notes.push(`Run <b>failed</b> after <b>${secs(childInfo.duration_ms)}</b>`);
  }
  return notes;
}

function buildChildDrilldownContent(childInfo, childRaw) {
  const sum = getSubagentSummary();
  const originMs = sum.origin_ms;
  const turns = childRaw ? buildTurns(childRaw.frames || [], childRaw.spans || null, null, `sub-${childInfo.index}-`) : [];
  const wrap = el('div', { class: 'dd-content' });

  // 1. Child Header Card
  const u = childInfo.usage;
  const jumps = [];
  if (childInfo.delegate_call) {
    const dc = childInfo.delegate_call;
    jumps.push(`<button class="dd-jump-btn" data-jump-dom="tool-${dc.turn}-${dc.tool_number}">↗ Parent Delegate (Turn ${dc.turn} #${dc.tool_number})</button>`);
  }
  for (const mc of (childInfo.message_calls || [])) {
    jumps.push(`<button class="dd-jump-btn" data-jump-dom="tool-${mc.turn}-${mc.tool_number}">↗ Parent MessageRun (Turn ${mc.turn} #${mc.tool_number})</button>`);
  }
  for (const wt of (childInfo.wakeup_turns || [])) {
    jumps.push(`<button class="dd-jump-btn wakeup" data-jump-turn="${wt}">⚡ Parent Wakeup (Turn ${wt})</button>`);
  }

  const header = el('div', { class: 'dd-header' },
    `<div class="dd-title-line"><h3>${esc(childInfo.title)}</h3>${statusBadgeHtml(childInfo.status)}` +
    `${modelBadgeHtml(childInfo.model_label, childInfo.model, childInfo.resolved_model)}<code>${esc(childInfo.id)}</code></div>` +
    `<div class="dd-metrics">` +
    `<span>Duration <b>${secs(childInfo.duration_ms)}</b> (${secs(childInfo.active_ms)} active)</span>` +
    `<span>Clock <b>+${secs(childInfo.offset_ms)} → +${secs(Math.max(childInfo.end_ms - originMs, 0))}</b></span>` +
    (u.has_cost ? `<span>Cost <b>${fmtCost(u.cost_usd)}</b></span>` : '') +
    `<span>Input <b>${fmtTokens(u.input_tokens)}</b></span>` +
    `<span>Cache read <b>${fmtTokens(u.cache_read_tokens)}</b> (${fmtPct(u.cache_hit_pct)})</span>` +
    `<span>Cache write <b>${fmtTokens(u.cache_write_tokens)}</b></span>` +
    `<span>Output <b>${fmtTokens(u.output_tokens)}</b></span>` +
    `</div>` +
    (jumps.length ? `<div class="dd-jumps">${jumps.join('')}</div>` : ''));

  header.querySelectorAll('[data-jump-dom]').forEach(btn => {
    btn.onclick = () => jumpTo(btn.dataset.jumpDom);
  });
  header.querySelectorAll('[data-jump-turn]').forEach(btn => {
    btn.onclick = () => {
      const target = document.getElementById(`turn-${btn.dataset.jumpTurn}`);
      if (target) {
        target.scrollIntoView({ behavior: 'smooth', block: 'start' });
        target.classList.remove('flash'); void target.offsetWidth; target.classList.add('flash');
      }
    };
  });
  wrap.append(header);

  // 2. Bottleneck Callouts
  const callouts = detectChildBottlenecks(childInfo, turns);
  if (callouts.length) {
    wrap.append(el('div', { class: 'dd-callouts' }, callouts.map(c => `<div class="dd-callout">${c}</div>`).join('')));
  }

  // 3. Per-LLM-Round Breakdown Table
  const rounds = childInfo.rounds || [];
  if (rounds.length) {
    const maxDur = Math.max(...rounds.map(r => r.duration_ms || 0), 1);
    const sourceLabel = rounds[0].source === 'span' ? 'Datadog chat_streaming spans' : 'ai_usage per-round timings';
    const rows = rounds.map(r => {
      const slow = (r.duration_ms || 0) >= 15000;
      const bigOut = (r.output_tokens || 0) >= 3000;
      const barW = r.duration_ms != null ? Math.max(Math.round(r.duration_ms / maxDur * 70), 2) : 0;
      const atOffset = r.start_ms != null ? `+${secs(Math.max(r.start_ms - childInfo.start_ms, 0))}` : '–';
      return `<tr class="${slow ? 'is-slow' : ''}">` +
        `<td>#${r.n}</td><td>${atOffset}</td>` +
        `<td>${secs(r.duration_ms)}${barW ? `<span class="dur-bar" style="width:${barW}px"></span>` : ''}</td>` +
        `<td>${esc(r.model || '')}</td>` +
        `<td>${(r.input_tokens || 0).toLocaleString()}</td>` +
        `<td>${(r.cache_read_tokens || 0).toLocaleString()}</td>` +
        `<td>${(r.cache_write_tokens || 0).toLocaleString()}</td>` +
        `<td class="${bigOut ? 'big-out' : ''}">${(r.output_tokens || 0).toLocaleString()}</td>` +
        `<td>${fmtPct(r.cache_hit_pct)}</td>` +
        `<td>${fmtCost(r.cost_usd)}</td></tr>`;
    }).join('');
    wrap.append(el('div', { class: 'dd-rounds-card' },
      `<h4><span>LLM Rounds (${rounds.length})</span><span style="font-weight:400;text-transform:none;letter-spacing:0">${esc(sourceLabel)}</span></h4>` +
      `<table class="dd-rounds"><tr><th>#</th><th>at</th><th>duration</th><th>model</th><th>input</th><th>cache read</th><th>cache write</th><th>output</th><th>cache %</th><th>cost</th></tr>${rows}</table>`));
  }

  // 4. Child Turn-by-Turn Breakdown
  if (!turns.length) {
    wrap.append(el('div', { class: 'event' }, 'No prompt turns recorded in this subagent log.'));
  }
  for (const turn of turns) {
    const card = el('div', { class: 'dd-turn' });
    const { body, contexts } = splitContext(promptText(turn.prompt));
    const head = el('div', { class: 'dd-turn-head' });
    const turnKind = turn.n === 1 ? 'Initial Task' : 'Follow-up (MessageRun)';
    head.append(el('h4', {},
      `Subagent Turn ${turn.n} <span class="pill-tag">${turnKind}</span>` +
      `<span class="muted" style="font-weight:400;font-size:12px">+${secs(Math.max(turn.start - originMs, 0))} · ${secs(turn.totalMs)} · ${turn.tools.length} tool${turn.tools.length === 1 ? '' : 's'}${turn.failures ? ` · <span style="color:var(--fail)">${turn.failures} failed</span>` : ''}${turn.stop ? ` · stop: ${esc(turn.stop)}` : ''}</span>`));

    const preview = body.replace(/\s+/g, ' ').slice(0, 140);
    const brief = el('details', { class: 'dd-brief' },
      `<summary><b>Task brief</b>: ${esc(preview)}${body.length > 140 ? '…' : ''}</summary>`);
    const briefBody = el('div', { class: 'brief-body' });
    briefBody.innerHTML = escapedWithChips(body);
    brief.append(briefBody);
    for (const ctx of contexts) {
      const ctxDetails = el('details', { class: 'ctx' }, '<summary>agent context</summary>');
      const pre = el('pre'); pre.textContent = ctx; ctxDetails.append(pre); brief.append(ctxDetails);
    }
    head.append(brief);
    head.append(renderTimeline(turn));
    card.append(head);

    const items = el('div', { class: 'dd-turn-items' });
    let prevEnd = turn.start;
    for (const item of turn.items) {
      const gapMs = item.start - prevEnd;
      if (gapMs > 300) {
        items.append(el('div', { class: `gap ${gapMs > SLOW_MODEL_MS ? 'slow' : ''}` },
          `${secs(gapMs)} gap · +${secs(item.start - turn.start)}`));
      }
      if (item.kind === 'thought') {
        const d = el('details', { class: 'thought' });
        const first = item.text.trim().split('\n').find(Boolean) || '';
        d.append(el('summary', {}, `<b>Thinking</b> · ${esc(first.replace(/\*\*/g, ''))} <span style="opacity:.7">· ${item.text.length.toLocaleString()} chars</span>`));
        const tb = el('div', { class: 'body' }); tb.textContent = item.text.trim();
        d.append(tb);
        items.append(d);
      } else if (item.kind === 'message') {
        items.append(el('div', { class: 'message' }, markdown(item.text)));
      } else if (item.kind === 'tool') {
        items.append(renderTool(item));
      } else if (item.kind === 'error') {
        items.append(el('div', { class: 'error-frame' }, esc(JSON.stringify(item.error, null, 2))));
      } else {
        items.append(el('div', { class: 'event' }, esc(item.text)));
      }
      prevEnd = Math.max(prevEnd, item.end ?? item.start);
    }
    card.append(items);
    wrap.append(card);
  }
  return wrap;
}

function openChildDrilldown(childId, scrollIntoView = false) {
  if (!waterfallRef) return;
  const { sum, drilldown, childLaneEls } = waterfallRef;
  const found = getChildById(childId);
  if (!found) return;

  activeChildId = childId;
  drilldown.classList.remove('hidden');
  childLaneEls.forEach((node, id) => node.classList.toggle('selected', id === childId));
  document.querySelectorAll('nav a.nav-subagent').forEach(a => a.classList.toggle('active', a.dataset.childId === childId));

  drilldown.innerHTML = '';
  const tabs = el('div', { class: 'dd-tabs' });
  for (const child of sum.children) {
    const tab = el('button', { class: `dd-tab${child.id === childId ? ' active' : ''}` },
      `<span class="st-dot ${esc(child.status)}" style="width:7px;height:7px;border-radius:50%;display:inline-block;background:var(${child.status === 'completed' ? '--tool' : child.status === 'failed' ? '--fail' : child.status === 'stopped' ? '--warn' : '--msg'})"></span>` +
      `<span>${esc(child.title)}</span><span class="muted">${esc(child.model_label)}${child.usage.has_cost ? ' · ' + fmtCost(child.usage.cost_usd) : ''}</span>`);
    tab.onclick = () => openChildDrilldown(child.id, false);
    tabs.append(tab);
  }
  const closeBtn = el('button', { class: 'dd-close', title: 'Close drilldown (Esc)' }, '✕ Close');
  closeBtn.onclick = closeChildDrilldown;
  tabs.append(closeBtn);
  drilldown.append(tabs);

  let content = childRenderCache.get(childId);
  if (!content) {
    content = buildChildDrilldownContent(found.info, found.raw);
    childRenderCache.set(childId, content);
  }
  drilldown.append(content);
  if (scrollIntoView) {
    drilldown.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }
}

function closeChildDrilldown() {
  if (!waterfallRef) return;
  activeChildId = null;
  waterfallRef.drilldown.classList.add('hidden');
  waterfallRef.childLaneEls.forEach(node => node.classList.remove('selected'));
  document.querySelectorAll('nav a.nav-subagent').forEach(a => a.classList.remove('active'));
}

// Inline button on parent Delegate / ReadRun / MessageRun / StopRun tool summaries.
function subagentToolAction(item) {
  if (!['Delegate', 'ReadRun', 'MessageRun', 'StopRun'].includes(item.name)) return null;
  const runId = item.output?.runId || item.input?.runId;
  const found = getChildById(runId);
  if (!found) return null;
  const btn = el('button', { class: 'inspect-child-btn', type: 'button', title: `Open inline trace for ${found.info.title}` },
    `Inspect: ${esc(found.info.title.slice(0, 34))}${found.info.title.length > 34 ? '…' : ''} →`);
  btn.onclick = e => {
    e.preventDefault();
    e.stopPropagation();
    openChildDrilldown(found.info.id, true);
  };
  return btn;
}

// Cleanly render parent Reactive Wakeup prompt notifications instead of raw XML.
function renderWakeupPrompt(turn, rawBody, wakeups) {
  const wrap = el('div');
  const rawNotifMeta = (DATA.frames || [])
    .filter(f => f.content?.method === 'session/prompt')[turn.n - 1]
    ?.content?.params?._meta?.['macro.dev/notifications']?.notifications || [];
  const isSystemWakeup = wakeups.some(wk => wk.system_turn !== false);

  if (!isSystemWakeup && rawBody.trim()) {
    const prompt = el('div', { class: 'prompt' });
    prompt.innerHTML = escapedWithChips(rawBody);
    wrap.append(prompt);
  }

  for (const wk of wakeups) {
    const found = getChildById(wk.run_id);
    const metaMatch = rawNotifMeta.find(n => (wk.id && n.id === wk.id) || (n.subjectId || n.subject_id) === wk.run_id);
    const dbMatch = (DATA.notifications || []).find(n => (wk.id && n.id === wk.id) || (n.subject_id || n.subjectId) === wk.run_id);
    const summaryText = wk.summary || metaMatch?.payload?.summary || dbMatch?.payload?.summary || '';
    const card = el('div', { class: 'wakeup-card' });
    const head = el('div', { class: 'wakeup-card-head' },
      `<span class="wakeup-badge">⚡ ${esc(wk.kind || 'subagent.finished')}</span>` +
      `<b>${esc(wk.title || found?.info.title || wk.run_id || 'Subagent')}</b>` +
      (wk.status ? statusBadgeHtml(wk.status === 'cancelled' ? 'stopped' : wk.status) : '') +
      (found ? modelBadgeHtml(found.info.model_label, found.info.model, found.info.resolved_model) : '') +
      (wk.cost_usd != null ? `<span class="muted">${fmtCost(wk.cost_usd)}</span>` : ''));
    if (found) {
      const btn = el('button', { class: 'inspect-child-btn', type: 'button', style: 'margin-left:auto' }, 'Inspect subagent trace →');
      btn.onclick = () => openChildDrilldown(found.info.id, true);
      head.append(btn);
    }
    card.append(head);
    if (summaryText) {
      card.append(el('div', { class: 'wakeup-card-summary' }, markdown(summaryText)));
    }
    wrap.append(card);
  }
  if (isSystemWakeup) {
    const raw = el('details', { class: 'ctx' }, '<summary>raw wakeup prompt</summary>');
    const pre = el('pre'); pre.textContent = rawBody; raw.append(pre);
    wrap.append(raw);
  }
  return wrap;
}

document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && activeChildId) closeChildDrilldown();
});
