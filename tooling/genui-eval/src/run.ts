/**
 * One case on one model and surface: the history up to the point where the
 * data has been read, then the model's turns, with its tool calls answered
 * the way production answers them, for up to three tool rounds.
 */
import { decodeView } from './interface';
import { complete, type ModelSpec } from './providers';
import { runProgram, type ProgramOutcome } from './sandbox';
import type { Interface, Message, Scenario, ToolCall, ToolResult, Usage, ViewAttempt } from './types';

export type Surface = 'session' | 'chat';

/**
 * Tool rounds that run a program or present a view (ExecuteCode, DisplayResults)
 * after the data was read: the first try and two retries. Discovery calls
 * (DescribeCodeTools, ReadCodeDocs, search) don't count, up to a cap on all calls.
 */
const MAX_VIEW_ROUNDS = 3;
const MAX_MODEL_CALLS = 8;

/** Whether a call runs a program or presents a view, as opposed to discovery. */
function isViewRound(calls: ToolCall[], surface: Surface): boolean {
  return calls.some((call) => (surface === 'session' ? call.name.endsWith('ExecuteCode') : call.name === 'DisplayResults'));
}

export interface RunRecord {
  caseId: string;
  ask: string;
  model: string;
  modelId: string;
  surface: Surface;
  round: string;
  /** The conversation after the system prompt, provider turns included. */
  messages: Message[];
  views: ViewAttempt[];
  programs: { round: number; source: string; outcome: ProgramOutcome }[];
  otherCalls: { round: number; name: string; args: unknown }[];
  modelCalls: { latencyMs: number; usage: Usage; stopReason: string }[];
  /** All the text the model wrote after reading the data. */
  replyText: string;
  /** The text written after the first view that decoded (or all of it, with no view). */
  proseAfterView: string;
  error: string | null;
  metrics: RunMetrics;
  judge?: JudgeScore;
}

export interface RunMetrics {
  presented: boolean;
  validFirstTry: boolean;
  validAfterRetries: boolean;
  attempts: number;
  widgetTypes: string[];
  expectedHit: boolean;
  /** The program that presented the final view read the data itself, rather than typing it in. */
  readInProgram: boolean | null;
  proseWords: number;
  latencyMs: number;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
}

export interface JudgeScore {
  component: number;
  faithfulness: number;
  clarity: number;
  componentReason: string;
  faithfulnessReason: string;
  clarityReason: string;
}

/** The fetch step's program, as a model would have written it. */
function fetchProgram(scenario: Scenario): string {
  const body = scenario.fetch
    .split('\n')
    .map((line) => `  ${line}`)
    .join('\n');
  return `import type { CodeContext } from '@macro-inc/sdk';\n\nexport async function main({ macro }: CodeContext) {\n${body}\n}\n`;
}

/** `ExecutionReceipt` as the model reads it. */
function receipt(executionId: string, outcome: ProgramOutcome): string {
  return JSON.stringify({
    executionId,
    status: outcome.status,
    activity: outcome.activity,
    result: outcome.result,
    error: outcome.error,
  });
}

/** The turn id block production appends to each prompt (`agent_runtime_protocol` action.rs). */
function invocationContext(turnId: string): string {
  const context = {
    version: 1,
    text: `<invocation turn_id="${turnId}">Use this turn_id for ExecuteCode calls originating in this prompt. Never substitute another turn's ID for a stale call.</invocation>`,
  };
  return `<m-agent-context>${JSON.stringify(context)}</m-agent-context>`;
}

/** Short stand-ins for SDK discovery: the data is the earlier program's reads. */
function discovery(scenario: Scenario): string {
  const lines = scenario.reads.map((read) => `- macro.${read.call}(...): ${read.label}; returns the records the earlier ExecuteCode result showed.`);
  return `SDK index for this task:\n${lines.join('\n')}\nexecution.views.present(view): presents a view; see the PresentView schema in ExecuteCode's description.`;
}

const UNAVAILABLE = 'This tool is not available here.';

/** Chat tools that change something or load other tools; the eval answers every other chat tool with the case's data. */
const CHAT_WRITES = ['CreateDocument', 'EditDocument', 'SendChannelMessage', 'ShareWithChannel', 'LoadTools', 'SearchTools', 'WebFetch', 'WebSearch'];

function widgetTypes(view: unknown): string[] {
  const types: string[] = [];
  const visit = (widgets: unknown) => {
    if (!Array.isArray(widgets)) return;
    for (const widget of widgets) {
      if (!widget || typeof widget !== 'object') continue;
      const { type, children } = widget as { type?: string; children?: unknown };
      if (type) types.push(type);
      visit(children);
    }
  };
  visit((view as { widgets?: unknown } | null)?.widgets);
  return types;
}

export function metricsFor(record: Omit<RunRecord, 'metrics'>, expected: string[]): RunMetrics {
  const finalView = [...record.views].reverse().find((attempt) => attempt.decoded)?.decoded ?? null;
  const types = finalView ? widgetTypes(finalView) : [];
  const meaningful = types.filter((type) => type !== 'md' && type !== 'container');
  const expectedHit = finalView
    ? meaningful.some((type) => expected.includes(type))
    : expected.includes('none');
  const presenter = record.programs.findLast((program) => program.outcome.presented.some((view) => view.decoded));
  const sum = (pick: (usage: Usage) => number) => record.modelCalls.reduce((total, call) => total + pick(call.usage), 0);
  return {
    presented: record.views.length > 0,
    validFirstTry: record.views.length > 0 && record.views[0].decoded !== null,
    validAfterRetries: finalView !== null,
    attempts: record.views.length,
    widgetTypes: [...new Set(types)],
    expectedHit,
    readInProgram: presenter ? presenter.outcome.activity.some((read) => read.status === 'succeeded') : null,
    proseWords: record.proseAfterView.trim() ? record.proseAfterView.trim().split(/\s+/).length : 0,
    latencyMs: record.modelCalls.reduce((total, call) => total + call.latencyMs, 0),
    inputTokens: sum((usage) => usage.inputTokens),
    cachedInputTokens: sum((usage) => usage.cachedInputTokens),
    outputTokens: sum((usage) => usage.outputTokens),
  };
}

export async function runCase(
  scenario: Scenario,
  model: ModelSpec,
  surface: Surface,
  round: string,
  iface: Interface,
  decoder: string,
): Promise<RunRecord> {
  const views: ViewAttempt[] = [];
  const programs: RunRecord['programs'] = [];
  const otherCalls: RunRecord['otherCalls'] = [];
  const modelCalls: RunRecord['modelCalls'] = [];
  const messages: Message[] = [];
  const prefix = iface.session.codeModeServerPrefix;
  const turnId = crypto.randomUUID();
  let executions = 0;

  if (surface === 'session') {
    const source = fetchProgram(scenario);
    const executionId = `exec-${scenario.id}-${executions++}`;
    const outcome = await runProgram(source, scenario.reads, decoder, executionId);
    if (outcome.status !== 'succeeded') throw new Error(`${scenario.id}: the fetch program failed: ${outcome.error}`);
    messages.push(
      { role: 'user', text: [scenario.ask, invocationContext(turnId)] },
      {
        role: 'assistant',
        text: '',
        calls: [{ id: 'toolu_eval_fetch', name: `${prefix}ExecuteCode`, args: { acting_as: 'requester', turn_id: turnId, source } }],
      },
      { role: 'tool', results: [{ callId: 'toolu_eval_fetch', name: `${prefix}ExecuteCode`, content: receipt(executionId, outcome), isError: false }] },
    );
  } else {
    const data =
      scenario.reads.length === 1
        ? scenario.reads[0].value
        : Object.fromEntries(scenario.reads.map((read) => [read.call.replace(/\(.*?\)/g, ''), read.value]));
    messages.push(
      { role: 'user', text: [scenario.ask] },
      { role: 'assistant', text: '', calls: [{ id: 'toolu_eval_fetch', name: scenario.chatTool, args: scenario.chatArgs }] },
      { role: 'tool', results: [{ callId: 'toolu_eval_fetch', name: scenario.chatTool, content: JSON.stringify(data), isError: false }] },
    );
  }

  const answer = async (call: ToolCall, index: number): Promise<ToolResult> => {
    const result = (content: string, isError = false): ToolResult => ({ callId: call.id, name: call.name, content, isError });
    const name = call.name.startsWith(prefix) ? call.name.slice(prefix.length) : call.name;
    if (surface === 'session' && name === 'ExecuteCode' && call.name.startsWith(prefix)) {
      const source = call.args.source;
      if (typeof source !== 'string') {
        return result('error deserializing tool call (possible hallucination): missing field `source`', true);
      }
      const executionId = `exec-${scenario.id}-${executions++}`;
      const outcome = await runProgram(source, scenario.reads, decoder, executionId, iface.offer);
      programs.push({ round: index, source, outcome });
      for (const attempt of outcome.presented) views.push({ round: index, ...attempt });
      return result(receipt(executionId, outcome));
    }
    if (surface === 'session' && (name === 'DescribeCodeTools' || name === 'ReadCodeDocs')) {
      otherCalls.push({ round: index, name, args: call.args });
      return result(discovery(scenario));
    }
    if (surface === 'chat' && name === 'DisplayResults') {
      const decoded = 'view' in call.args ? decodeView(decoder, call.args.view, iface.offer) : { error: 'missing field `view`' };
      views.push({ round: index, raw: call.args.view ?? null, decoded: decoded.ok ?? null, error: decoded.error ?? null });
      return decoded.error !== undefined
        ? result(`error deserializing tool call (possible hallucination): ${decoded.error}`, true)
        : result(JSON.stringify({ view: decoded.ok }));
    }
    // Chat's read tools all find the same workspace data.
    if (surface === 'chat' && !CHAT_WRITES.includes(name)) {
      otherCalls.push({ round: index, name, args: call.args });
      return result(messages[2].role === 'tool' ? messages[2].results[0].content : '{}');
    }
    otherCalls.push({ round: index, name, args: call.args });
    return result(UNAVAILABLE, true);
  };

  const system = surface === 'session' ? iface.session.systemPrompt : iface.chat.systemPrompt;
  const tools = surface === 'session' ? iface.session.tools : iface.chat.tools;
  const replies: { index: number; text: string }[] = [];
  let error: string | null = null;
  let viewRounds = 0;
  try {
    for (let index = 0; index < MAX_MODEL_CALLS; index++) {
      const completion = await complete(model, { system, tools, messages });
      modelCalls.push({ latencyMs: completion.latencyMs, usage: completion.usage, stopReason: completion.stopReason });
      messages.push({ role: 'assistant', text: completion.text, calls: completion.calls, raw: completion.raw });
      if (completion.text.trim()) replies.push({ index, text: completion.text });
      if (completion.calls.length === 0) break;
      if (isViewRound(completion.calls, surface)) viewRounds++;
      if (viewRounds > MAX_VIEW_ROUNDS || index === MAX_MODEL_CALLS - 1) {
        error = viewRounds > MAX_VIEW_ROUNDS
          ? `still running programs after ${MAX_VIEW_ROUNDS} tool rounds`
          : `still calling tools after ${MAX_MODEL_CALLS} model calls`;
        break;
      }
      const results = await Promise.all(completion.calls.map((call) => answer(call, index)));
      messages.push({ role: 'tool', results });
    }
  } catch (caught) {
    error = String(caught);
  }

  const firstView = views.find((attempt) => attempt.decoded);
  const proseAfterView = replies
    .filter((reply) => !firstView || reply.index > firstView.round)
    .map((reply) => reply.text)
    .join('\n\n');
  const record = {
    caseId: scenario.id,
    ask: scenario.ask,
    model: model.name,
    modelId: model.id,
    surface,
    round,
    messages,
    views,
    programs,
    otherCalls,
    modelCalls,
    replyText: replies.map((reply) => reply.text).join('\n\n'),
    proseAfterView,
    error,
  };
  return { ...record, metrics: metricsFor(record, scenario.expected) };
}
