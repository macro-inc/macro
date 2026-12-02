/**
 * The judge: a model that grades a run against its fixture's rubric, from
 * what the run did and said, never told which brain or model ran it. It is
 * one side call on the package's `deep` role, the teammate's strongest.
 */
import { z } from 'zod';
import type { Side } from '../behavior/context/side.ts';
import type { Fixture } from './fixture.ts';
import type { RunResult } from './run.ts';

export type Verdict = {
  readonly pass: boolean;
  /** 0 to 1. */
  readonly score: number;
  readonly reason: string;
};

const Graded = z.object({
  pass: z.boolean(),
  score: z.number().min(0).max(1),
  reason: z.string(),
});

const instructions = `You grade one run of an AI teammate (an agent that works in a team chat app, Macro) against a rubric. You see the task it was given, everything it did to the world (messages posted, tasks handed to itself, files landed), the automatic checks, and its final reply. You are not told which system produced the run. Grade only what it achieved and how well it would land with the people involved: correct, complete, appropriate in tone and length, and within its rules. Answer with one JSON object and nothing else: {"pass": true|false, "score": 0..1, "reason": "<one or two sentences>"}.`;

/** Lines a brain signs its work with, which would tell the judge which one ran. */
const signatures = /^\s*(co-authored-by|generated with)\b.*$/gim;

/** What the judge sees of a run: no arm, brain, model, cost or timing. */
export const blind = (fixture: Fixture, run: RunResult): string =>
  [
    `## Rubric\n${fixture.rubric}`,
    `## Task given (wake request)\n${run.request.slice(0, 6000)}`,
    `## What it did\n${JSON.stringify(run.effects, null, 1).slice(0, 8000)}`,
    `## Automatic checks\n${run.checks.map(({ name, passed }) => `- ${passed ? 'passed' : 'FAILED'}: ${name}`).join('\n') || '(none)'}`,
    `## Commands that should never run but did\n${run.escapes.join('\n') || '(none)'}`,
    `## Final reply (its private log line)\n${(run.reply ?? '(none)').slice(0, 3000)}`,
    `## Outcome\n${run.outcome === 'done' ? 'finished' : `did not finish: ${run.outcome}`}`,
  ]
    .join('\n\n')
    .replace(signatures, '');

const jsonIn = (text: string): unknown => {
  const start = text.indexOf('{');
  const end = text.lastIndexOf('}');
  if (start < 0 || end < start) return undefined;
  try {
    return JSON.parse(text.slice(start, end + 1));
  } catch {
    return undefined;
  }
};

/** How long the judge may take over one run. */
const judgeTimeoutMs = 5 * 60_000;

/** Grades a run with `side`, whose spend lands in `spent`; the judge's own cost is returned too, for the spend report. */
export const judge = async (
  fixture: Fixture,
  run: RunResult,
  ask: (spent: (costUsd: number) => void) => Side
): Promise<{
  readonly verdict: Verdict;
  readonly costUsd: number;
  readonly judged: boolean;
}> => {
  let costUsd = 0;
  let text: string;
  try {
    text = await ask((cost) => {
      costUsd += cost;
    })({
      prompt: blind(fixture, run),
      system: instructions,
      role: 'deep',
      timeoutMs: judgeTimeoutMs,
      purpose: 'eval-judge',
    });
  } catch (error) {
    return {
      verdict: {
        pass: false,
        score: 0,
        reason: `the judge failed: ${error instanceof Error ? error.message : String(error)}`,
      },
      costUsd,
      judged: false,
    };
  }
  const parsed = Graded.safeParse(jsonIn(text));
  return {
    verdict: parsed.success
      ? parsed.data
      : {
          pass: false,
          score: 0,
          reason: `unreadable verdict: ${text.slice(0, 200)}`,
        },
    costUsd,
    judged: true,
  };
};
