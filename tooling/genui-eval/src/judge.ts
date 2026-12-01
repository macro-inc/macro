/**
 * Claude Opus scores each run's final view against the case: the component
 * choice, faithfulness to the case's facts, and clarity, 1-5 with a
 * one-line reason each.
 */
import * as anthropic from './providers/anthropic';
import { providerKey } from './providers';
import type { JudgeScore, RunRecord } from './run';
import type { Scenario } from './types';

export const JUDGE_MODEL = 'claude-opus-5-5';

const RUBRIC = `You grade one answer from an AI assistant inside a work app. The assistant can show a "view": structured widgets (charts, tables, stats, comparisons, choices, callouts, steps, timelines, cards, markdown) drawn in the conversation, plus prose. Some questions are best answered by prose alone.

Score 1-5 (5 best) on:
- component: is the widget choice right for the ask and the data? A single number wants a stat or a sentence, not a chart; a trend wants a line; categories want bars; a decision between options wants a comparison; a pick the user must make wants choices; a plan wants steps; a factual one-liner wants no view. Penalize missing views where one clearly helps, and views where prose was enough.
- faithfulness: are the numbers, names, dates and order exactly those in the facts and data? Any invented, dropped or wrong value is a serious fault. Units and formats (currency, percent) must be right.
- clarity: would a busy person understand it at a glance? Titles, labels, ordering, number formatting, no clutter, prose that adds the takeaway instead of restating the view.

Call the score tool once. Each reason is one short line naming the specific issue or strength.`;

const SCORE_TOOL = {
  name: 'score',
  description: 'Record the scores.',
  parameters: {
    type: 'object',
    properties: {
      component: { type: 'integer', minimum: 1, maximum: 5 },
      componentReason: { type: 'string' },
      faithfulness: { type: 'integer', minimum: 1, maximum: 5 },
      faithfulnessReason: { type: 'string' },
      clarity: { type: 'integer', minimum: 1, maximum: 5 },
      clarityReason: { type: 'string' },
    },
    required: ['component', 'componentReason', 'faithfulness', 'faithfulnessReason', 'clarity', 'clarityReason'],
  },
};

export async function judge(scenario: Scenario, record: RunRecord): Promise<JudgeScore> {
  const finalView = [...record.views].reverse().find((attempt) => attempt.decoded)?.decoded;
  const prompt = [
    `User ask: ${scenario.ask}`,
    `Widgets a good answer would use: ${scenario.expected.join(', ')}`,
    `Facts the answer must be faithful to:\n${scenario.facts.map((fact) => `- ${fact}`).join('\n')}`,
    `The data the assistant read:\n${JSON.stringify(scenario.reads.map((read) => read.value))}`,
    finalView
      ? `The view the assistant presented:\n${JSON.stringify(finalView, null, 1)}`
      : `The assistant presented no view.${record.views.length ? ` It tried ${record.views.length} time(s) and every attempt failed to decode.` : ''}`,
    `The assistant's prose${finalView ? ' after the view' : ''}:\n${record.proseAfterView || '(none)'}`,
  ].join('\n\n');
  const completion = await anthropic.complete(
    providerKey('anthropic'),
    {
      model: JUDGE_MODEL,
      system: RUBRIC,
      tools: [SCORE_TOOL],
      messages: [{ role: 'user', text: [prompt] }],
    },
  );
  const call = completion.calls.find((candidate) => candidate.name === 'score');
  if (!call) throw new Error(`the judge did not score: ${completion.text.slice(0, 200)}`);
  return call.args as unknown as JudgeScore;
}
