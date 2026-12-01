import { describe, expect, test } from 'bun:test';
import type { CommitResult } from '../commit.ts';
import {
  batchMessage,
  committer,
  looks,
  pacing,
  waitFor,
} from '../committer.ts';

/** A clock that only moves when the test moves it; sleepers wake as it passes them. */
const manualClock = (start: string) => {
  let now = Temporal.Instant.from(start);
  let sleepers: {
    readonly until: Temporal.Instant;
    readonly wake: () => void;
  }[] = [];
  const settle = async (): Promise<void> => {
    for (let round = 0; round < 20; round += 1) await Promise.resolve();
  };
  return {
    now: () => now,
    sleep: (ms: number) =>
      new Promise<void>((wake) => {
        sleepers.push({
          until: now.add({ milliseconds: Math.max(0, ms) }),
          wake,
        });
      }),
    /** Moves time forward, waking every sleeper on the way, in order. */
    advance: async (seconds: number): Promise<void> => {
      const end = now.add({ seconds });
      for (;;) {
        await settle();
        const next = sleepers
          .filter(({ until }) => Temporal.Instant.compare(until, end) <= 0)
          .sort((a, b) => Temporal.Instant.compare(a.until, b.until))[0];
        if (next === undefined) break;
        sleepers = sleepers.filter((sleeper) => sleeper !== next);
        if (Temporal.Instant.compare(next.until, now) > 0) now = next.until;
        next.wake();
      }
      now = end;
      await settle();
    },
  };
};

const start = '2026-12-01T12:00:00Z';

/** A tree with nothing to save. */
const nothing = async (): Promise<boolean> => false;

const recording = (result: CommitResult = 'pushed') => {
  const messages: string[] = [];
  return {
    messages,
    commit: async (message: string): Promise<CommitResult> => {
      messages.push(message);
      return result;
    },
  };
};

describe('waitFor', () => {
  const now = Temporal.Instant.from(start);
  test('an urgent change settles briefly; anything else waits for the next look', () => {
    expect(
      waitFor({
        firstAsked: now,
        urgent: true,
        lastCommit: undefined,
        now,
      }).total('seconds')
    ).toBe(2);
    expect(
      waitFor({
        firstAsked: now,
        urgent: false,
        lastCommit: undefined,
        now,
      }).total('seconds')
    ).toBe(30);
  });
  test('never sooner than the gap after the last commit', () => {
    const lastCommit = now.subtract({ seconds: 3 });
    expect(
      waitFor({ firstAsked: now, urgent: true, lastCommit, now }).total(
        'seconds'
      )
    ).toBe(7);
  });
  test('never negative', () => {
    expect(
      waitFor({
        firstAsked: now.subtract({ minutes: 5 }),
        urgent: false,
        lastCommit: undefined,
        now,
      }).sign
    ).toBe(0);
  });
});

describe('batchMessage', () => {
  test('names the job and what happened', () => {
    expect(
      batchMessage([
        { what: 'blocked', job: 'sign up for Slack', urgent: true },
      ])
    ).toBe('teammate: job "sign up for Slack" blocked');
    expect(
      batchMessage([
        { what: 'reported', job: 'a', urgent: true },
        { what: 'done', job: 'a', urgent: true },
      ])
    ).toBe('teammate: job "a" reported, done');
    expect(
      batchMessage([
        { what: 'created', job: 'a', urgent: true },
        { what: 'created', job: 'b', urgent: true },
        { what: 'reported', job: 'a', urgent: true },
      ])
    ).toBe('teammate: 3 updates (2 jobs)');
    expect(batchMessage([{ what: 'sessions', urgent: false }])).toBe(
      'teammate: sessions'
    );
  });
});

describe('committer', () => {
  test('batches urgent changes that arrive together into one commit', async () => {
    const clock = manualClock(start);
    const git = recording();
    const commits = committer({
      commit: git.commit,
      unsaved: nothing,
      clock,
      log: () => {},
    });
    commits.soon({ what: 'created', job: 'a', urgent: true });
    await clock.advance(1);
    commits.soon({ what: 'reported', job: 'a', urgent: true });
    expect(git.messages).toEqual([]);
    await clock.advance(1);
    expect(git.messages).toEqual(['teammate: job "a" created, reported']);
  });

  test('keeps the gap between commits', async () => {
    const clock = manualClock(start);
    const git = recording();
    const commits = committer({
      commit: git.commit,
      unsaved: nothing,
      clock,
      log: () => {},
    });
    commits.soon({ what: 'created', job: 'a', urgent: true });
    await clock.advance(2);
    expect(git.messages).toHaveLength(1);
    commits.soon({ what: 'done', job: 'a', urgent: true });
    // Asked at 2 s, right after a commit: it waits out the 10 s gap, to 12 s.
    await clock.advance(9);
    expect(git.messages).toHaveLength(1);
    await clock.advance(1);
    expect(git.messages).toEqual([
      'teammate: job "a" created',
      'teammate: job "a" done',
    ]);
  });

  test('an urgent change does not wait out a pending beat', async () => {
    const clock = manualClock(start);
    const git = recording();
    const commits = committer({
      commit: git.commit,
      unsaved: nothing,
      clock,
      log: () => {},
    });
    commits.soon({ what: 'sessions', urgent: false });
    await clock.advance(10);
    commits.soon({ what: 'blocked', job: 'a', urgent: true });
    await clock.advance(5);
    // The first ask was 10 s before, so the urgent settle has long passed.
    expect(git.messages).toEqual(['teammate: 2 updates (1 job)']);
    await clock.advance(120);
    expect(git.messages).toHaveLength(1);
  });

  test('a batch that did not reach the remote is tried again, backing off', async () => {
    const clock = manualClock(start);
    const results: CommitResult[] = ['push-failed', 'pull-failed', 'pushed'];
    const messages: string[] = [];
    const lines: string[] = [];
    const commits = committer({
      unsaved: nothing,
      commit: async (message) => {
        messages.push(message);
        return results.shift() ?? 'clean';
      },
      clock,
      log: (line) => lines.push(line),
    });
    commits.soon({ what: 'done', job: 'a', urgent: true });
    await clock.advance(2);
    expect(messages).toHaveLength(1);
    // 20 s after the first failure, then 40 s after the second.
    await clock.advance(19);
    expect(messages).toHaveLength(1);
    await clock.advance(1);
    expect(messages).toHaveLength(2);
    await clock.advance(40);
    expect(messages).toEqual([
      'teammate: job "a" done',
      'teammate: job "a" done',
      'teammate: job "a" done',
    ]);
    expect(lines).toEqual([
      'committer: push-failed; retrying in 20 s',
      'committer: pull-failed; retrying in 40 s',
    ]);
    // Through: nothing more to commit.
    await clock.advance(600);
    expect(messages).toHaveLength(3);
  });

  test('a commit that throws keeps its changes for the next try', async () => {
    const clock = manualClock(start);
    let fail = true;
    const messages: string[] = [];
    const commits = committer({
      unsaved: nothing,
      commit: async (message) => {
        messages.push(message);
        if (fail) throw new Error('lock busy');
        return 'pushed';
      },
      clock,
      log: () => {},
    });
    commits.soon({ what: 'created', job: 'a', urgent: true });
    await clock.advance(2);
    fail = false;
    await clock.advance(pacing.gap.total('seconds') * 2);
    expect(messages).toEqual([
      'teammate: job "a" created',
      'teammate: job "a" created',
    ]);
  });

  test('flush commits what is pending at once', async () => {
    const clock = manualClock(start);
    const git = recording();
    const commits = committer({
      commit: git.commit,
      unsaved: nothing,
      clock,
      log: () => {},
    });
    commits.soon({ what: 'sessions', urgent: false });
    expect(await commits.flush()).toBe('pushed');
    expect(git.messages).toEqual(['teammate: sessions']);
    expect(await commits.flush()).toBeUndefined();
  });
  test('a failed batch that was not urgent retries after its backoff, not another beat', async () => {
    const clock = manualClock(start);
    const results: CommitResult[] = ['push-failed', 'pushed'];
    const messages: string[] = [];
    const commits = committer({
      unsaved: nothing,
      commit: async (message) => {
        messages.push(message);
        return results.shift() ?? 'clean';
      },
      clock,
      log: () => {},
    });
    commits.soon({ what: 'session', urgent: false });
    await clock.advance(30);
    expect(messages).toHaveLength(1);
    await clock.advance(19);
    expect(messages).toHaveLength(1);
    await clock.advance(1);
    expect(messages).toHaveLength(2);
  });

  test('a wait that a commit in between made too early waits again, keeping the gap', async () => {
    const clock = manualClock(start);
    const at: number[] = [];
    const began = Temporal.Instant.from(start);
    const commits = committer({
      unsaved: nothing,
      // Each commit takes 2 s.
      commit: async () => {
        at.push(clock.now().since(began).total('seconds'));
        await clock.sleep(2_000);
        return 'pushed';
      },
      clock,
      log: () => {},
    });
    commits.soon({ what: 'created', job: 'a', urgent: true });
    // The first commit starts at 2 s and ends at 4 s; an ask at 3 s is due
    // 10 s after that commit ended, not 2 s after it was asked.
    await clock.advance(3);
    commits.soon({ what: 'reported', job: 'a', urgent: true });
    await clock.advance(30);
    expect(at).toEqual([2, 14]);
  });

  test('a look commits a changed tree at once, and nothing when nothing changed', async () => {
    const clock = manualClock(start);
    const git = recording();
    const tree = { changed: false };
    const commits = committer({
      commit: async (message) => {
        tree.changed = false;
        return git.commit(message);
      },
      unsaved: async () => tree.changed,
      clock,
      log: () => {},
    });
    await commits.look();
    await clock.advance(120);
    expect(git.messages).toEqual([]);

    tree.changed = true;
    await commits.look();
    await clock.advance(0);
    expect(git.messages).toEqual(['teammate: saved changes']);

    // Saved: the next looks find nothing, and nothing is committed or pushed.
    await commits.look();
    await clock.advance(120);
    expect(git.messages).toHaveLength(1);
  });

  test('a look keeps the gap after the last commit', async () => {
    const clock = manualClock(start);
    const git = recording();
    const commits = committer({
      commit: git.commit,
      unsaved: async () => true,
      clock,
      log: () => {},
    });
    commits.soon({ what: 'done', job: 'a', urgent: true });
    await clock.advance(2);
    await commits.look();
    await clock.advance(9);
    expect(git.messages).toHaveLength(1);
    await clock.advance(1);
    expect(git.messages).toEqual([
      'teammate: job "a" done',
      'teammate: saved changes',
    ]);
  });

  test('a look leaves what is already asked for, or backing off, to its own wait', async () => {
    const clock = manualClock(start);
    const results: CommitResult[] = ['push-failed', 'pushed'];
    const messages: string[] = [];
    let looked = 0;
    const commits = committer({
      commit: async (message) => {
        messages.push(message);
        return results.shift() ?? 'clean';
      },
      unsaved: async () => {
        looked += 1;
        return true;
      },
      clock,
      log: () => {},
    });
    commits.soon({ what: 'done', job: 'a', urgent: true });
    await clock.advance(2);
    // The push failed: the batch backs off 20 s, and a look doesn't hurry it.
    await commits.look();
    await clock.advance(10);
    expect(messages).toHaveLength(1);
    expect(looked).toBe(0);
    await clock.advance(10);
    expect(messages).toEqual([
      'teammate: job "a" done',
      'teammate: job "a" done',
    ]);
  });

  test('a look that fails to read the tree is logged, and changes nothing', async () => {
    const clock = manualClock(start);
    const git = recording();
    const lines: string[] = [];
    const commits = committer({
      commit: git.commit,
      unsaved: async () => {
        throw new Error('no git');
      },
      clock,
      log: (line) => lines.push(line),
    });
    await commits.look();
    await clock.advance(60);
    expect(git.messages).toEqual([]);
    expect(lines).toEqual(['committer: looking failed: Error: no git']);
  });

  test('sync commits now even with nothing pending, taking what is', async () => {
    const clock = manualClock(start);
    const git = recording('clean');
    const commits = committer({
      commit: git.commit,
      unsaved: nothing,
      clock,
      log: () => {},
    });
    expect(await commits.sync('sync: changes made outside a run')).toBe(
      'clean'
    );
    commits.soon({ what: 'wake', urgent: false });
    await commits.sync('sync: changes made outside a run');
    expect(git.messages).toEqual([
      'teammate: sync: changes made outside a run',
      'teammate: 2 updates',
    ]);
    // The wake went with the sync: its own wait finds nothing.
    await clock.advance(60);
    expect(git.messages).toHaveLength(2);
  });

  test('a sync that did not reach the remote is retried after its backoff, with nothing else asked', async () => {
    const clock = manualClock(start);
    const results: CommitResult[] = ['push-failed', 'pushed'];
    const messages: string[] = [];
    const commits = committer({
      commit: async (message) => {
        messages.push(message);
        return results.shift() ?? 'clean';
      },
      unsaved: nothing,
      clock,
      log: () => {},
    });
    expect(await commits.sync('sync')).toBe('push-failed');
    await clock.advance(19);
    expect(messages).toHaveLength(1);
    await clock.advance(1);
    expect(messages).toEqual(['teammate: sync', 'teammate: sync']);
  });

  test('a look during a running commit waits out the gap after it', async () => {
    const clock = manualClock(start);
    const at: number[] = [];
    const began = Temporal.Instant.from(start);
    const commits = committer({
      // Each commit takes 2 s.
      commit: async () => {
        at.push(clock.now().since(began).total('seconds'));
        await clock.sleep(2_000);
        return 'pushed';
      },
      unsaved: async () => true,
      clock,
      log: () => {},
    });
    commits.soon({ what: 'created', job: 'a', urgent: true });
    await clock.advance(3);
    // The first commit runs from 2 s to 4 s; a look at 3 s commits at 14 s.
    await commits.look();
    await clock.advance(30);
    expect(at).toEqual([2, 14]);
  });
});

test('looks: one every 30 s, for as long as it is read', async () => {
  const clock = manualClock(start);
  const beats = looks(clock)[Symbol.asyncIterator]();
  const first = beats.next();
  await clock.advance(29);
  let done = false;
  void first.then(() => {
    done = true;
  });
  await clock.advance(0);
  expect(done).toBe(false);
  await clock.advance(1);
  expect(await first).toEqual({ done: false, value: 'look' });
  expect(pacing.every.total('seconds')).toBe(30);
});
