/**
 * The checks the handover checker's test files run. Exploration is split
 * across `handover-explore-<n>.checker.test.ts` by `EXPLORED_PARTS` so the
 * parts run in parallel; `handover.checker.test.ts` runs the scripts and
 * compares with the known violations.
 */
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { match } from 'ts-pattern';
import { afterAll, describe, expect, it } from 'vitest';
import {
  explains,
  explore,
  minimal,
  runScript,
  type ViolationKey,
  violationKey,
} from './explore';
import { KNOWN_VIOLATIONS } from './known-violations';
import { SCENARIOS, SCRIPTS } from './scenarios';

export const DEEP = process.env.HANDOVER_CHECKER_DEEP === '1';

/**
 * The explored scenarios, by name, in the test file that explores them. Every
 * scenario is in exactly one part (`handover.checker.test.ts`). Each part takes
 * about a minute, except the first, whose one scenario takes nearly two. The
 * web Vitest config deals `*.checker.test.ts` files round-robin across Main
 * Tests' three shards in path order, so the first shard gets parts 1 and 4 and
 * `handover-plants`: part 4 stays short to make up for the other two.
 */
export const EXPLORED_PARTS: string[][] = [
  [
    "two tabs, the owner's engine dies and its page hides",
    'three tabs, one fault',
  ],
  [
    'two tabs, one fault',
    'one tab, one fault, in webkit',
    'two tabs, a tab leaving, one late message',
  ],
  [
    'an older and a newer tab, one fault',
    'two tabs, one fault, in gecko',
    'two tabs, one fault, one reordered message',
  ],
  [
    'two tabs, one late message',
    'one tab, its database cannot be read and its engine dies',
    'two tabs, two faults',
  ],
  [
    'two tabs, one closing, one reordered message',
    'one tab, one fault',
    'one tab, one fault, in gecko',
  ],
  [
    'an older and a newer tab, one fault, in webkit',
    'two tabs, one fault, in webkit',
  ],
];

/** Writes `report` to `<HANDOVER_CHECKER_REPORT>/<name>.json` after the file. */
function reportTo(name: string): unknown[] {
  const report: unknown[] = [];
  afterAll(() => {
    const dir = process.env.HANDOVER_CHECKER_REPORT;
    if (dir)
      writeFileSync(join(dir, `${name}.json`), JSON.stringify(report, null, 1));
  });
  return report;
}

/** The found violations no known one accounts for. */
function unknown(found: ViolationKey[]): string[] {
  return found
    .filter(
      (violation) =>
        !KNOWN_VIOLATIONS.some((known) => explains(known, violation))
    )
    .map(violationKey);
}

/** Explores the scenarios of `EXPLORED_PARTS[part]` to their bounds. */
export function checkExplored(part: number): void {
  const names = EXPLORED_PARTS[part];
  const report = reportTo(`explore-${part + 1}`);
  describe(`handover checker, part ${part + 1}`, () => {
    for (const { scenario, bound } of SCENARIOS.filter(
      (entry) => names.includes(entry.scenario.name) && (DEEP || !entry.deep)
    )) {
      it(
        `finds nothing new: ${scenario.name}`,
        async () => {
          const started = Date.now();
          const result = await explore(scenario, bound);
          report.push({
            ms: Date.now() - started,
            ...result,
          });
          // Where it can afford to, the deep run checks that merging states
          // hides nothing.
          if (DEEP && bound.maxFaults + bound.maxDelays === 1) {
            const all = await explore(scenario, { ...bound, prune: false });
            report.push({ unpruned: scenario.name, runs: all.runs });
            expect(all.truncated, 'the unpruned run was complete').toBe(false);
            expect(all.cutShort, 'unpruned runs that hit a step cap').toBe(0);
            expect(all.findings.map(violationKey).sort()).toEqual(
              result.findings.map(violationKey).sort()
            );
          }
          expect(unknown(result.findings)).toEqual([]);
          expect(result.truncated, 'the bound was explored in full').toBe(
            false
          );
          expect(result.cutShort, 'runs that hit a step cap').toBe(0);
        },
        10 * 60 * 60_000
      );
    }
  });
}

/** Runs every script, and compares what they find with the known violations. */
export function checkScripts(): void {
  const report = reportTo('scripts');
  const everything: ViolationKey[] = [];
  describe('handover checker, scripts', () => {
    it('explores every scenario in exactly one part', () => {
      const parts = EXPLORED_PARTS.flat();
      expect(parts.toSorted()).toEqual(
        SCENARIOS.map(({ scenario }) => scenario.name).toSorted()
      );
    });

    for (const { name, pages, script, unwritten, browser } of SCRIPTS) {
      it(`finds nothing new: ${name}`, async () => {
        const result = await runScript(pages, script, browser);
        report.push({
          scenario: name,
          findings: result.violations,
          steps: result.steps,
        });
        everything.push(...result.violations);
        expect(unknown(result.violations)).toEqual([]);
        expect(result.cutShort, 'the run hit a step cap').toBe(false);
        // Each head the script sent was answered and written by an engine, or,
        // answered too late, refused rather than said to be written.
        const outcomes = script.flatMap(
          (
            step
          ): {
            settled: string | undefined;
            written: boolean | undefined;
          }[] => {
            if (!('send' in step)) return [];
            if (unwritten) return [{ settled: undefined, written: undefined }];
            const settled = match(step.settle ?? 'commit')
              .with('commit', () => 'committed')
              .with('rollback', () => 'rolled-back')
              .with('defer', () => 'deferred')
              .exhaustive();
            return [{ settled, written: true }];
          }
        );
        expect(
          result.deliveries?.map(({ settled, written }) => ({
            settled,
            written,
          }))
        ).toEqual(outcomes);
      }, 60_000);
    }

    it('still finds every known violation', () => {
      const found = minimal(everything).map(violationKey);
      const stale = KNOWN_VIOLATIONS.filter((known) => !known.deep)
        .map(violationKey)
        .filter((known) => !found.includes(known));
      expect(stale).toEqual([]);
    });
  });
}
