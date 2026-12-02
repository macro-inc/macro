// Take-overs as a source the agent keeps running through: delivered again after a restart, and never in a reply's way.
import { describe, expect, test } from 'bun:test';
import { behavior, serve } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import { lifecycle } from '@macro-inc/muppet/core/hook';
import { screenHandlers } from '../../../events/handlers/screen.ts';
import { screenSources } from '../../../events/sources/screen.ts';
import type { ScreenPorts } from '../context.ts';
import type { Ack, ControlEvent, DriveRecord } from '../control.ts';

const record: DriveRecord = {
  driveId: 'd1',
  driver: { name: 'Alex Rivera' },
  takenAt: '2026-12-01T12:00:00Z',
};

/** The harness's files and the area's own, in memory. */
const files = () => {
  const state = {
    advisory: undefined as string | undefined,
    drive: undefined as DriveRecord | undefined,
    acked: undefined as Ack | undefined,
    interrupted: undefined as string | undefined,
    resumed: undefined as { driveId: string; taskId: string } | undefined,
  };
  const ports: ScreenPorts = {
    config: {
      advisory: 'advisory',
      drive: 'drive',
      acked: 'acked',
      interrupted: 'interrupted',
      resumed: 'resumed',
    },
    observe: async () => ({
      advisory: state.advisory,
      drive: state.drive,
      now: '2026-12-01T12:00:09Z',
    }),
    acked: async () => state.acked,
    ack: async (ack) => {
      state.acked = ack;
    },
    interrupt: async (driveId) => {
      state.interrupted = driveId;
    },
    interrupted: async (driveId) => state.interrupted === driveId,
    resumedBy: async (driveId, taskId) => {
      state.resumed = { driveId, taskId };
    },
    resumer: async (driveId) =>
      state.resumed?.driveId === driveId ? state.resumed.taskId : undefined,
  };
  return { state, ports };
};

const noSleep = { sleep: async () => undefined };

describe('the computer source', () => {
  test('delivers a take-over again when a restart cut its handling short', async () => {
    const { state, ports } = files();
    state.advisory = 'human:d1:1';
    state.drive = record;

    const first = screenSources({
      screen: ports,
      clock: noSleep,
    }).sources.computer[Symbol.asyncIterator]();
    expect((await first.next()).value).toMatchObject({
      kind: 'controlTaken',
      driveId: 'd1',
    });
    // The process stops before its handlers finish: nothing is acknowledged.
    expect(state.acked).toBe(undefined);

    const second = screenSources({
      screen: ports,
      clock: noSleep,
    }).sources.computer[Symbol.asyncIterator]();
    expect((await second.next()).value).toMatchObject({
      kind: 'controlTaken',
      driveId: 'd1',
    });
    state.advisory = undefined;
    state.drive = {
      ...record,
      returnedAt: '2026-12-01T12:05:00Z',
      note: 'done',
    };
    // Asking for the next one acknowledges the take-over, then sees the hand-back.
    expect((await second.next()).value).toMatchObject({
      kind: 'controlReturned',
      driveId: 'd1',
      note: 'done',
    });
    expect(state.acked).toEqual({ driveId: 'd1', phase: 'taken' });
  });
});

async function* events(...list: ControlEvent[]) {
  yield* list;
}

/** Runs a reply and take-overs side by side, as the agent's process does. */
const run = async ({
  computer,
  interruptedIn,
  resumedIn,
  running = [],
}: {
  readonly computer: AsyncIterable<ControlEvent>;
  readonly interruptedIn?: string;
  /** The drive a job was told of, and the job. */
  readonly resumedIn?: { driveId: string; taskId: string };
  /** The jobs running at the hand-back. */
  readonly running?: readonly string[];
}) => {
  const { state, ports } = files();
  state.interrupted = interruptedIn;
  state.resumed = resumedIn;
  const seen: string[] = [];
  let finishReply = () => {};
  const replyMayFinish = new Promise<void>((resolve) => {
    finishReply = resolve;
  });
  let tookOver = () => {};
  const takeOverHandled = new Promise<void>((resolve) => {
    tookOver = resolve;
  });
  const logged: object[] = [];

  const built = behavior()
    .decorate({
      screen: ports,
      steer: {
        running: {
          job: async (taskId: string) =>
            running.includes(taskId)
              ? {
                  wakeId: '0190e3b0-0000-7000-8000-000000000001',
                  event: 'digests',
                  startedAt: '2026-12-01T10:00:00Z',
                  job: { taskId, label: 'sign up' },
                }
              : undefined,
        },
      },
      log: {
        event: async (_stream: string, entry: object) => {
          logged.push(entry);
          if ('event' in entry && entry.event === 'controlTaken') tookOver();
        },
        file: (stream: string) => stream,
      },
    })
    .source({
      replies: source(
        (async function* () {
          yield 'a message';
        })()
      ),
    })
    .use(screenHandlers(behavior().source({ computer: source(computer) })))
    .on(
      (sources) => sources.replies,
      async (message, { wake }) => {
        seen.push(`reply to ${message}: started`);
        const woke = await wake(message);
        seen.push(`reply: ${woke.kind}`);
      }
    )
    .on(
      (sources) => sources.hooks.failed,
      async ({ error }) => {
        seen.push(`failed: ${error}`);
      }
    );

  const wakes: string[] = [];
  const served = serve(built, lifecycle(), {
    wakeFor: async (request) => {
      wakes.push(request);
      if (request === 'a message') {
        // The reply is still being written when the take-over lands.
        await takeOverHandled;
        seen.push('take-over handled mid-reply');
        await replyMayFinish;
        return { kind: 'done', reply: 'answered' };
      }
      return { kind: 'done', reply: 'resumed' };
    },
    accept: async () => undefined,
  });
  finishReply();
  await served;
  return { seen, wakes, logged };
};

describe('a take-over during a reply', () => {
  const taken: ControlEvent = {
    kind: 'controlTaken',
    driveId: 'd1',
    driver: { name: 'Alex Rivera' },
    at: '2026-12-01T12:00:00Z',
  };
  const returned: ControlEvent = {
    kind: 'controlReturned',
    driveId: 'd1',
    driver: { name: 'Alex Rivera' },
    note: 'Signed you in; carry on.',
    at: '2026-12-01T12:05:00Z',
  };

  test("doesn't stop the reply, and wakes nothing while the person drives", async () => {
    const { seen, wakes, logged } = await run({
      computer: events(taken, returned),
    });
    expect(seen).toEqual([
      'reply to a message: started',
      'take-over handled mid-reply',
      'reply: done',
    ]);
    // Nothing was refused during the drive, so the hand-back wakes nothing either.
    expect(wakes).toEqual(['a message']);
    expect(logged).toEqual([
      { event: 'controlTaken', drive: 'd1' },
      { event: 'controlReturned', drive: 'd1', interrupted: false },
    ]);
  });

  test('a hand-back after refused steps wakes the agent to look again and carry on, with the note', async () => {
    const { wakes } = await run({
      computer: events(taken, returned),
      interruptedIn: 'd1',
    });
    expect(wakes[0]).toBe('a message');
    expect(wakes[1]).toContain('Alex Rivera has handed your computer back');
    expect(wakes[1]).toContain('They left a note: Signed you in; carry on.');
    expect(wakes[1]).toContain('Look at the screen before you act on it');
  });

  test('a hand-back a running job was told of wakes nothing: the job carries on by itself', async () => {
    const { wakes, logged } = await run({
      computer: events(taken, returned),
      interruptedIn: 'd1',
      resumedIn: { driveId: 'd1', taskId: 'j1' },
      running: ['j1'],
    });
    expect(wakes).toEqual(['a message']);
    expect(logged.at(-1)).toEqual({
      event: 'controlReturned',
      drive: 'd1',
      interrupted: false,
    });
  });

  test('a job told of the take-over that ended before the hand-back hears nothing more, so the hand-back still wakes', async () => {
    const { wakes } = await run({
      computer: events(taken, returned),
      interruptedIn: 'd1',
      resumedIn: { driveId: 'd1', taskId: 'j1' },
    });
    expect(wakes[1]).toContain('Alex Rivera has handed your computer back');
  });
});
