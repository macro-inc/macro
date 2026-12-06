import { describe, expect, test } from 'bun:test';
import type { Status } from '@macro-inc/muppet/utilities/schedules';
import { created, type Digest } from '../../jobs/digest.ts';
import {
  ageBucket,
  commitFindings,
  type Finding,
  findingKey,
  grew,
  jobFindings,
  scheduleFindings,
  stuck,
  stuckSection,
  watchFindings,
} from '../stuck.ts';

const now = Temporal.Instant.from('2026-12-01T12:00:00Z');
const ago = (minutes: number): Temporal.Instant => now.subtract({ minutes });
const iso = (minutes: number): string => ago(minutes).toString();

const job = (over: Partial<Digest>): Digest => ({
  ...created({ id: 'j1', label: 'sign up', request: 'r', now: ago(600) }),
  ...over,
});

describe('age buckets', () => {
  test('are the same between two boundaries, then whole days', () => {
    expect(ageBucket(29 * 60_000)).toBe('just now');
    expect(ageBucket(30 * 60_000)).toBe('over 30 min');
    expect(ageBucket(119 * 60_000)).toBe('over 30 min');
    expect(ageBucket(2 * 3_600_000)).toBe('over 2 h');
    expect(ageBucket(8 * 3_600_000)).toBe('over 8 h');
    expect(ageBucket(25 * 3_600_000)).toBe('over 1 day');
    expect(ageBucket(49 * 3_600_000)).toBe('over 2 days');
  });

  test('a finding is new when it is new or a bucket older, never when it is gone', () => {
    const finding: Finding = {
      kind: 'blocked',
      subject: 'j1',
      since: ago(25 * 60),
      text: 't',
    };
    const key = findingKey(finding, now);
    expect(key).toBe('blocked:j1:over 1 day');
    expect(grew([key], [key])).toEqual([]);
    expect(grew([], [key])).toEqual([]);
    expect(grew([key], undefined)).toEqual([key]);
    // A day later, the reminder is due again.
    expect(findingKey(finding, now.add({ hours: 24 }))).toBe(
      'blocked:j1:over 2 days'
    );
    // A run that ended without its final word is new once, however old.
    const ended: Finding = { ...finding, kind: 'unfinished' };
    expect(findingKey(ended, now)).toBe(
      findingKey(ended, now.add({ hours: 20 }))
    );
  });
});

describe('jobs', () => {
  test('a running job is stalled since it last did or said anything', () => {
    const [found] = jobFindings(
      [
        job({
          status: 'running',
          run: { bootId: 'b', startedAt: iso(90) },
        }),
      ],
      now
    );
    expect(found?.kind).toBe('stalled');
    expect(found?.since).toEqual(ago(90));
  });

  test("a quiet notice isn't progress; a report is", () => {
    const running = (over: Partial<Digest>) =>
      jobFindings(
        [
          job({
            status: 'running',
            run: { bootId: 'b', startedAt: iso(180), quietNoticeAt: iso(5) },
            ...over,
          }),
        ],
        now
      )[0]?.since;
    expect(running({})).toEqual(ago(180));
    expect(
      running({
        reports: [
          {
            kind: 'milestone',
            text: 'halfway',
            at: iso(40),
            delivery: { status: 'posted', messageId: 'm' },
          },
        ],
      })
    ).toEqual(ago(40));
  });

  test('a blocked job is stuck since its blocker', () => {
    const [found] = jobFindings(
      [
        job({
          status: 'blocked',
          blocker: { text: 'which plan?', at: iso(26 * 60) },
        }),
      ],
      now
    );
    expect(found).toMatchObject({ kind: 'blocked', subject: 'j1' });
    expect(found?.since).toEqual(ago(26 * 60));
  });

  test('a run that ended on the fallback line is unfinished, for a day', () => {
    const ended = (minutes: number) =>
      job({
        status: 'failed',
        run: {
          bootId: 'b',
          startedAt: iso(minutes + 10),
          endedAt: iso(minutes),
          outcome: 'failed',
          fallback: { status: 'posted', messageId: 'm' },
        },
      });
    expect(jobFindings([ended(60)], now).map(({ kind }) => kind)).toEqual([
      'unfinished',
    ]);
    expect(jobFindings([ended(25 * 60)], now)).toEqual([]);
    // Its final word given: finished.
    expect(
      jobFindings(
        [
          job({
            status: 'done',
            run: {
              bootId: 'b',
              startedAt: iso(70),
              endedAt: iso(60),
              outcome: 'done',
            },
          }),
        ],
        now
      )
    ).toEqual([]);
  });

  test('a queued job is never stuck here', () => {
    expect(jobFindings([job({ status: 'queued' })], now)).toEqual([]);
  });
});

const status = (over: Partial<Status>): Status => ({
  name: 'standup',
  schedule: { rule: 'FREQ=DAILY;BYHOUR=9' },
  when: 'every day at 09:00',
  next: iso(45),
  paused: false,
  running: false,
  ...over,
});

describe('schedules', () => {
  test('one whose firing is past due has missed it', () => {
    const [found] = scheduleFindings([status({ missed: 2 })]);
    expect(found).toMatchObject({ kind: 'missed', subject: 'standup' });
    expect(found?.text).toContain('2 firings passed over');
  });

  test('a paused, running or finished one has not', () => {
    expect(
      scheduleFindings([
        status({ paused: true }),
        status({ running: true }),
        status({ next: null }),
      ])
    ).toEqual([]);
  });
});

describe('commits and watches', () => {
  test('the oldest unpushed commit and a failing committer', () => {
    expect(
      commitFindings({ oldestUnpushed: ago(40), failingSince: ago(35) }).map(
        ({ subject }) => subject
      )
    ).toEqual(['push', 'committer']);
    expect(
      commitFindings({ oldestUnpushed: undefined, failingSince: undefined })
    ).toEqual([]);
  });

  test('a watch is waiting since the heartbeat first saw it', () => {
    expect(
      watchFindings(
        [
          { name: 'code', file: 'state/run/mail/code' },
          { name: 'new', file: 'x' },
        ],
        { code: iso(150) }
      )
    ).toEqual([
      {
        kind: 'waiting',
        subject: 'code',
        since: ago(150),
        text: 'Watch "code" is still waiting for state/run/mail/code',
      },
    ]);
  });
});

describe('the section', () => {
  test('keeps what is old enough, oldest first, each with its bucket', () => {
    const findings: readonly Finding[] = [
      { kind: 'stalled', subject: 'a', since: ago(40), text: 'A' },
      { kind: 'blocked', subject: 'b', since: ago(23 * 60), text: 'B' },
      { kind: 'waiting', subject: 'c', since: ago(200), text: 'C' },
      { kind: 'unfinished', subject: 'd', since: ago(5), text: 'D' },
    ];
    const kept = stuck(findings, now);
    expect(kept.map(({ subject }) => subject)).toEqual(['c', 'a', 'd']);
    expect(stuckSection(kept, now)).toBe(
      [
        '## Is anything stuck?',
        '- [over 2 h] C.',
        '- [over 30 min] A.',
        '- [just now] D.',
      ].join('\n')
    );
    expect(stuckSection([], now)).toBe('');
  });
});
