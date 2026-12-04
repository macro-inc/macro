/**
 * How long a visible tab waits for an engine when the tab that owns it is
 * hidden, frozen, killed or its engine dies, in virtual time. The report
 * (`HANDOVER_TIMING_REPORT`) holds the numbers; the tests hold the bounds.
 */
import { writeFileSync } from 'node:fs';
import { afterAll, describe, expect, it } from 'vitest';
import { longestWait, type ScriptStep } from './explore';
import type { Browser } from './world';

type Case = {
  name: string;
  browser: Browser;
  script: ScriptStep[];
  trigger: ScriptStep[];
  /**
   * The longest tab2 may wait, in ms: what a visible-tab takeover waits
   * today for the same fault. Null: until the frozen owner thaws, which
   * the window never reaches.
   */
  atMostMs: number | null;
};

const WINDOW_MS = 5 * 60_000;

/** tab1 owns the engine; both tabs hide, and tab1 has been hidden 30 s. */
const LONE_HIDDEN_OWNER: ScriptStep[] = [
  { waitMs: 5_000 },
  { kind: 'hide', page: 'tab2' },
  { kind: 'hide', page: 'tab1' },
  { waitMs: 30_000 },
];

const BOTH_VISIBLE: ScriptStep[] = [{ waitMs: 5_000 }];

const CASES: Case[] = [
  {
    name: 'idle hidden owner, then tab2 is shown',
    browser: 'chromium',
    script: LONE_HIDDEN_OWNER,
    trigger: [{ kind: 'show', page: 'tab2' }],
    atMostMs: 1_000,
  },
  {
    name: 'hidden owner frozen (announced), then tab2 is shown',
    browser: 'chromium',
    script: LONE_HIDDEN_OWNER,
    trigger: [
      { kind: 'freeze', page: 'tab1' },
      { kind: 'show', page: 'tab2' },
    ],
    atMostMs: 1_000,
  },
  {
    name: 'hidden owner frozen (silently), then tab2 is shown',
    browser: 'gecko',
    script: LONE_HIDDEN_OWNER,
    trigger: [
      { kind: 'freeze', page: 'tab1' },
      { kind: 'show', page: 'tab2' },
    ],
    atMostMs: null,
  },
  {
    name: 'hidden owner killed, then tab2 is shown',
    browser: 'chromium',
    script: LONE_HIDDEN_OWNER,
    trigger: [
      { kind: 'kill', page: 'tab1' },
      { kind: 'show', page: 'tab2' },
    ],
    atMostMs: 1_000,
  },
  {
    name: "hidden owner's engine dies, then tab2 is shown",
    browser: 'chromium',
    script: LONE_HIDDEN_OWNER,
    trigger: [
      { kind: 'crash-engine', page: 'tab1' },
      { kind: 'show', page: 'tab2' },
    ],
    atMostMs: 8_000,
  },
  {
    name: 'hidden owner frozen (silently), tab2 is shown, the owner thaws a minute later',
    browser: 'gecko',
    script: LONE_HIDDEN_OWNER,
    trigger: [
      { kind: 'freeze', page: 'tab1' },
      { kind: 'show', page: 'tab2' },
      { waitMs: 60_000 },
      { kind: 'thaw', page: 'tab1' },
    ],
    atMostMs: 61_500,
  },
  {
    name: 'visible-tab takeover: the owner hides',
    browser: 'chromium',
    script: BOTH_VISIBLE,
    trigger: [{ kind: 'hide', page: 'tab1' }],
    atMostMs: 1_000,
  },
  {
    name: 'visible-tab takeover: the owner hides and is frozen (announced)',
    browser: 'chromium',
    script: BOTH_VISIBLE,
    trigger: [
      { kind: 'hide', page: 'tab1' },
      { kind: 'freeze', page: 'tab1' },
    ],
    atMostMs: 1_000,
  },
  {
    name: 'visible-tab takeover: the owner hides and is frozen (silently)',
    browser: 'gecko',
    script: BOTH_VISIBLE,
    trigger: [
      { kind: 'hide', page: 'tab1' },
      { kind: 'freeze', page: 'tab1' },
    ],
    atMostMs: null,
  },
  {
    name: 'visible-tab takeover: the owner hides, is frozen (silently), and thaws a minute later',
    browser: 'gecko',
    script: BOTH_VISIBLE,
    trigger: [
      { kind: 'hide', page: 'tab1' },
      { kind: 'freeze', page: 'tab1' },
      { waitMs: 60_000 },
      { kind: 'thaw', page: 'tab1' },
    ],
    atMostMs: 61_500,
  },
  {
    name: "visible-tab takeover: the owner's engine dies",
    browser: 'chromium',
    script: BOTH_VISIBLE,
    trigger: [{ kind: 'crash-engine', page: 'tab1' }],
    atMostMs: 8_000,
  },
  {
    name: 'visible-tab takeover: the owner is killed',
    browser: 'chromium',
    script: BOTH_VISIBLE,
    trigger: [{ kind: 'kill', page: 'tab1' }],
    atMostMs: 1_000,
  },
];

const report: { name: string; longestWaitMs: number | null }[] = [];

afterAll(() => {
  const path = process.env.HANDOVER_TIMING_REPORT;
  if (path) writeFileSync(path, JSON.stringify(report, null, 1));
});

describe('handover timing', () => {
  for (const entry of CASES) {
    it(entry.name, async () => {
      const waited = await longestWait({
        pages: [1, 1],
        browser: entry.browser,
        script: entry.script,
        trigger: entry.trigger,
        waiter: 'tab2',
        windowMs: WINDOW_MS,
      });
      report.push({ name: entry.name, longestWaitMs: waited ?? null });
      if (entry.atMostMs === null) expect(waited).toBeUndefined();
      else expect(waited).toBeLessThanOrEqual(entry.atMostMs);
    }, 120_000);
  }
});
