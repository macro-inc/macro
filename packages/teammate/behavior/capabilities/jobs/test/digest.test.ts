import { describe, expect, test } from 'bun:test';
import {
  answeredWhileRunning,
  claim,
  created,
  type Digest,
  Digest as DigestSchema,
  ended,
  endingOf,
  interrupted,
  lost,
  matchAnswer,
  maxAttempts,
  needsFallback,
  pick,
  queuePosition,
  reported,
  resumed,
  statusText,
} from '../digest.ts';

const t0 = Temporal.Instant.from('2026-12-01T12:00:00Z');
const after = (minutes: number): Temporal.Instant => t0.add({ minutes });
const boot = 'boot-1';

const job = (
  id: string,
  minutes = 0,
  extra: Partial<Parameters<typeof created>[0]> = {}
): Digest =>
  created({
    id,
    label: `job ${id}`,
    request: `do ${id}`,
    asker: { channelId: 'dm' },
    now: after(minutes),
    ...extra,
  });

describe('created', () => {
  test('is queued, valid and round-trips through JSON', () => {
    const digest = job('a');
    expect(digest.status).toBe('queued');
    expect(DigestSchema.parse(JSON.parse(JSON.stringify(digest)))).toEqual(
      digest
    );
  });
  test('refuses an id that looks like a path, and empty text', () => {
    expect(() => job('../x')).toThrow('not a job id');
    expect(() =>
      created({ id: 'a', label: ' ', request: 'x', now: t0 })
    ).toThrow('label: empty');
  });
});

describe('pick: one job at a time', () => {
  test('runs the oldest queued job when nothing runs', () => {
    const picked = pick([job('b', 2), job('a', 1)], after(5), boot);
    expect(picked.kind === 'run' && picked.job.id).toBe('a');
  });
  test('a running job of this boot holds the slot', () => {
    const running = claim(job('a', 1), boot, after(2));
    const picked = pick([running, job('b', 0)], after(5), boot);
    expect(picked.kind).toBe('busy');
  });
  test("a run of another boot doesn't hold the slot", () => {
    const old = claim(job('a', 1), 'boot-0', after(2));
    const picked = pick([old, job('b', 3)], after(5), boot);
    expect(picked.kind === 'run' && picked.job.id).toBe('b');
    expect(interrupted([old, job('b', 3)], boot).map(({ id }) => id)).toEqual([
      'a',
    ]);
  });
  test('waits for notBefore, and says when the next is due', () => {
    const later = job('a', 0, { notBefore: after(30) });
    const picked = pick([later], after(5), boot);
    expect(picked).toEqual({ kind: 'idle', next: after(30) });
    const now = pick([later], after(31), boot);
    expect(now.kind).toBe('run');
  });
  test('blocked, done and failed jobs are never picked', () => {
    const blocked = ended(
      reported(claim(job('a'), boot, t0), blockerReport(after(1)), after(1)),
      'blocked',
      after(2)
    );
    expect(pick([blocked], after(3), boot)).toEqual({ kind: 'idle' });
  });
  test('queue position follows queue order', () => {
    const digests = [job('c', 3), job('a', 1), job('b', 2)];
    expect(queuePosition(digests, 'a')).toBe(1);
    expect(queuePosition(digests, 'c')).toBe(3);
    expect(queuePosition(digests, 'x')).toBeUndefined();
  });
});

const blockerReport = (when: Temporal.Instant, messageId = 'm-blocker') => ({
  kind: 'blocker' as const,
  text: 'What email should I use?',
  at: when.toString(),
  delivery: { status: 'posted' as const, messageId },
});

describe('a run and its reports', () => {
  test('a blocker opens what the job waits on; a later milestone closes it', () => {
    const running = claim(job('a'), boot, t0);
    const blocked = reported(running, blockerReport(after(1)), after(1));
    expect(blocked.blocker).toEqual({
      text: 'What email should I use?',
      at: after(1).toString(),
      messageId: 'm-blocker',
    });
    const past = reported(
      blocked,
      {
        kind: 'milestone',
        text: 'got past it',
        at: after(2).toString(),
        delivery: { status: 'coalesced' },
      },
      after(2)
    );
    expect(past.blocker).toBeUndefined();
  });
  test('a pending report is replaced once its delivery is known', () => {
    const running = claim(job('a'), boot, t0);
    const pending = {
      kind: 'final' as const,
      text: 'done',
      outcome: 'done' as const,
      at: after(1).toString(),
      delivery: { status: 'pending' as const },
    };
    const once = reported(running, pending, after(1));
    const twice = reported(
      once,
      { ...pending, delivery: { status: 'posted', messageId: 'm1' } },
      after(1)
    );
    expect(twice.reports).toHaveLength(1);
    expect(twice.reports[0]?.delivery).toEqual({
      status: 'posted',
      messageId: 'm1',
    });
  });
  test('the final word decides how the run ended', () => {
    const running = claim(job('a'), boot, t0);
    const finalDone = reported(
      running,
      {
        kind: 'final',
        text: 'all set',
        outcome: 'done',
        at: after(1).toString(),
        delivery: { status: 'posted', messageId: 'm' },
      },
      after(1)
    );
    expect(endingOf(finalDone, 'timed_out')).toBe('done');
    expect(needsFallback(finalDone, 'done')).toBe(false);
    expect(ended(finalDone, 'done', after(2)).status).toBe('done');
  });
  test('ending with an open blocker and no final word blocks, with no fallback', () => {
    const blocked = reported(
      claim(job('a'), boot, t0),
      blockerReport(after(1)),
      after(1)
    );
    const outcome = endingOf(blocked, 'done');
    expect(outcome).toBe('blocked');
    expect(needsFallback(blocked, outcome)).toBe(false);
    const after2 = ended(blocked, 'blocked', after(2));
    expect(after2.status).toBe('blocked');
    expect(after2.run?.outcome).toBe('blocked');
  });
  test('ending with nothing said fails, and the process says so', () => {
    const running = claim(job('a'), boot, t0);
    const outcome = endingOf(running, 'done');
    expect(outcome).toBe('failed');
    expect(needsFallback(running, outcome)).toBe(true);
    const settled = ended(running, 'failed', after(1), {
      status: 'posted',
      messageId: 'fb',
    });
    expect(settled.status).toBe('failed');
    expect(settled.run?.fallback).toEqual({
      status: 'posted',
      messageId: 'fb',
    });
  });
});

describe('lost to a restart', () => {
  test('goes back to its place in the queue for another run', () => {
    const first = claim(job('a', 1), 'boot-0', after(2));
    const back = lost(first, after(10));
    expect(back.status).toBe('queued');
    expect(back.queuedAt).toBe(after(1).toString());
    expect(back.run?.outcome).toBe('lost');
    // It goes ahead of newer work.
    const picked = pick([job('b', 5), back], after(11), boot);
    expect(picked.kind === 'run' && picked.job.id).toBe('a');
  });
  test(`fails after ${maxAttempts} runs`, () => {
    let digest = job('a');
    for (let attempt = 1; attempt < maxAttempts; attempt += 1)
      digest = lost(claim(digest, 'boot-0', t0), t0);
    const last = lost(claim(digest, 'boot-0', t0), after(1));
    expect(last.status).toBe('failed');
    expect(last.attempts).toBe(maxAttempts);
  });
});

describe('resume on an answer', () => {
  const blockedJob = (
    id: string,
    asker: { channelId: string; root?: string },
    blockerId: string
  ): Digest =>
    ended(
      reported(
        claim(job(id, 0, { asker }), boot, t0),
        blockerReport(after(1), blockerId),
        after(1)
      ),
      'blocked',
      after(2)
    );

  test('a reply in the blocker thread resumes that job', () => {
    const a = blockedJob('a', { channelId: 'dm' }, 'mb-a');
    const b = blockedJob('b', { channelId: 'dm' }, 'mb-b');
    const found = matchAnswer([a, b], {
      channelId: 'dm',
      messageId: 'm1',
      at: after(10).toString(),
      root: 'mb-b',
    });
    expect(found.kind === 'resume' && [found.job.id, found.match]).toEqual([
      'b',
      'thread',
    ]);
  });
  test('a message outside threads resumes the only blocked job there', () => {
    const a = blockedJob('a', { channelId: 'dm' }, 'mb-a');
    const elsewhere = blockedJob('x', { channelId: 'other' }, 'mb-x');
    const found = matchAnswer([a, elsewhere], {
      channelId: 'dm',
      messageId: 'm1',
      at: after(10).toString(),
    });
    expect(found.kind === 'resume' && [found.job.id, found.match]).toEqual([
      'a',
      'only',
    ]);
  });
  test('two blocked jobs and no thread: the reply run decides', () => {
    const a = blockedJob('a', { channelId: 'dm' }, 'mb-a');
    const b = blockedJob('b', { channelId: 'dm' }, 'mb-b');
    expect(
      matchAnswer([a, b], {
        channelId: 'dm',
        messageId: 'm1',
        at: after(10).toString(),
      }).kind
    ).toBe('ambiguous');
  });
  test('a reply in an unrelated thread resumes nothing', () => {
    const a = blockedJob('a', { channelId: 'dm' }, 'mb-a');
    expect(
      matchAnswer([a], {
        channelId: 'dm',
        messageId: 'm1',
        at: after(10).toString(),
        root: 'zzz',
      }).kind
    ).toBe('none');
  });
  test('a job asked in a thread is answered in that thread', () => {
    const a = blockedJob('a', { channelId: 'team', root: 't1' }, 'mb-a');
    const found = matchAnswer([a], {
      channelId: 'team',
      messageId: 'm1',
      at: after(10).toString(),
      root: 't1',
    });
    expect(found.kind).toBe('resume');
  });
  test('resuming keeps its place, records the answer and clears the blocker', () => {
    const a = blockedJob('a', { channelId: 'dm' }, 'mb-a');
    const back = resumed(a, 'm-answer', after(5));
    expect(back.status).toBe('queued');
    expect(back.blocker).toBeUndefined();
    expect(back.answers).toEqual([
      { messageId: 'm-answer', at: after(5).toString() },
    ]);
    expect(back.queuedAt).toBe(a.queuedAt);
  });
  test('only a blocked job resumes', () => {
    expect(() => resumed(job('a'), 'm', t0)).toThrow('is queued');
  });
});

describe('statusText', () => {
  test('shows the running job, the queue in order, and what blocks', () => {
    const running = claim(job('a', 0), boot, after(1));
    const queued = job('b', 2);
    const blocked = ended(
      reported(
        claim(job('c', 3), boot, after(3)),
        blockerReport(after(4)),
        after(4)
      ),
      'blocked',
      after(4)
    );
    const text = statusText([queued, blocked, running], after(10));
    expect(text).toBe(
      [
        '- a "job a" (for channel dm): running for 9 min; no update yet',
        '- b "job b" (for channel dm): queued, 1st in line, after "job a"; no update yet',
        '- c "job c" (for channel dm): blocked 6 min, waiting on: "What email should I use?"; last update 6 min ago, blocker: "What email should I use?"',
      ].join('\n')
    );
  });
  test('drops jobs finished more than an hour ago', () => {
    const done = ended(claim(job('a'), boot, t0), 'done', after(1));
    expect(statusText([done], after(30))).toContain('done 29 min ago');
    expect(statusText([done], after(120))).toBe('None.');
  });
});

describe('waiting is only for a blocker someone can answer', () => {
  test('a blocker that failed to post, or with nobody asking, fails the run', () => {
    const unposted = reported(
      claim(job('a'), boot, t0),
      { ...blockerReport(after(1)), delivery: { status: 'failed' } },
      after(1)
    );
    expect(endingOf(unposted, 'done')).toBe('failed');
    const nobody = reported(
      claim(created({ id: 'b', label: 'b', request: 'r', now: t0 }), boot, t0),
      blockerReport(after(1)),
      after(1)
    );
    expect(endingOf(nobody, 'done')).toBe('failed');
  });

  test('a blocker kept back as a repeat still waits on the one posted before', () => {
    const once = reported(
      claim(job('a'), boot, t0),
      blockerReport(after(1)),
      after(1)
    );
    const again = reported(
      once,
      { ...blockerReport(after(2)), delivery: { status: 'coalesced' } },
      after(2)
    );
    expect(again.blocker?.messageId).toBe('m-blocker');
    // When the post it waits on went out: an answer between the two counts.
    expect(again.blocker?.at).toBe(after(1).toString());
    expect(endingOf(again, 'done')).toBe('blocked');
  });

  test('an answer that came while the run was ending puts it straight back in line', () => {
    const blocking = reported(
      claim(job('a'), boot, t0),
      blockerReport(after(1)),
      after(1)
    );
    const answered = answeredWhileRunning(blocking, 'm-answer', after(2));
    expect(answeredWhileRunning(answered, 'm-answer', after(3))).toBe(answered);
    const settled = ended(answered, 'blocked', after(3));
    expect(settled.status).toBe('queued');
    expect(settled.blocker).toBeUndefined();
  });

  test('only a message after the blocker, and never the same one twice, answers it', () => {
    const blocked = ended(
      reported(claim(job('a'), boot, t0), blockerReport(after(5)), after(5)),
      'blocked',
      after(6)
    );
    const message = { channelId: 'dm', messageId: 'm1', root: 'm-blocker' };
    expect(
      matchAnswer([blocked], { ...message, at: after(4).toString() }).kind
    ).toBe('none');
    expect(
      matchAnswer([blocked], { ...message, at: after(7).toString() }).kind
    ).toBe('resume');
    const back = resumed(blocked, 'm1', after(7));
    const blockedAgain = ended(
      reported(
        claim(back, boot, after(8)),
        blockerReport(after(9), 'm-b2'),
        after(9)
      ),
      'blocked',
      after(9)
    );
    // The first answer, replayed, doesn't resume it again.
    expect(
      matchAnswer([blockedAgain], {
        channelId: 'dm',
        messageId: 'm1',
        at: after(7).toString(),
      }).kind
    ).toBe('none');
  });

  test('a job still running on a posted blocker can take its answer', () => {
    const running = reported(
      claim(job('a'), boot, t0),
      blockerReport(after(1)),
      after(1)
    );
    const found = matchAnswer([running], {
      channelId: 'dm',
      messageId: 'm1',
      at: after(2).toString(),
      root: 'm-blocker',
    });
    expect(found.kind).toBe('resume');
  });
});
