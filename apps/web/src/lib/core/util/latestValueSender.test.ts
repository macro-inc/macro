import { describe, expect, it } from 'vitest';
import { createLatestValueSender } from './latestValueSender';

function deferred() {
  let settle!: (done: boolean) => void;
  let fail!: (error: Error) => void;
  const promise = new Promise<boolean>((resolve, reject) => {
    settle = resolve;
    fail = reject;
  });
  return { promise, settle, fail };
}

describe('sending the latest value', () => {
  it('sends only the newest value asked for while a send runs, after it', async () => {
    const sent: string[] = [];
    const first = deferred();
    const sender = createLatestValueSender<string>({
      surface: 'test',
      send: (value) => {
        sent.push(value);
        return value === 'a' ? first.promise : Promise.resolve(true);
      },
    });
    const runs = [sender.send('a'), sender.send('b'), sender.send('c')];
    expect(sent).toEqual(['a']);
    first.settle(true);
    await Promise.all(runs);
    expect(sent).toEqual(['a', 'c']);
  });

  it('keeps sending after a send throws', async () => {
    const sent: string[] = [];
    const first = deferred();
    const sender = createLatestValueSender<string>({
      surface: 'test',
      send: (value) => {
        sent.push(value);
        return value === 'a' ? first.promise : Promise.resolve(true);
      },
    });
    const failed = sender.send('a');
    first.fail(new Error('offline'));
    await failed;
    await sender.send('b');
    expect(sent).toEqual(['a', 'b']);
  });

  it('sends a value asked for again, since someone else may have changed it', async () => {
    const sent: string[] = [];
    const sender = createLatestValueSender<string>({
      surface: 'test',
      send: async (value) => {
        sent.push(value);
        return true;
      },
    });
    await sender.send('a');
    await sender.send('a');
    expect(sent).toEqual(['a', 'a']);
  });

  it('sends a value asked for just as the last request finishes', async () => {
    const ticks = async (count: number) => {
      for (let i = 0; i < count; i++) await Promise.resolve();
    };
    // Ask for a new value at each microtask while a request with nothing to send unwinds.
    for (const count of [0, 1, 2, 3, 4, 5, 6]) {
      const sent: string[] = [];
      const sender = createLatestValueSender<string>({
        surface: 'test',
        initial: 'live',
        same: (applied, next) => applied === next,
        send: async (value) => {
          sent.push(value);
          return true;
        },
      });
      const first = sender.send('live');
      await ticks(count);
      await sender.send('trashed');
      await first;
      expect(sent, `asked after ${count} microtasks`).toEqual(['trashed']);
    }
  });

  it('sends again after a failed send, since it may have landed anyway', async () => {
    const sent: string[] = [];
    const sender = createLatestValueSender<string>({
      surface: 'test',
      initial: 'live',
      same: (applied, next) => applied === next,
      send: async (value) => {
        sent.push(value);
        return value !== 'trashed';
      },
    });
    await sender.send('trashed');
    await sender.send('live');
    expect(sent).toEqual(['trashed', 'live']);
  });

  it('answers whether the value asked for is still owed', async () => {
    const first = deferred();
    const sender = createLatestValueSender<string>({
      surface: 'test',
      send: (value) => (value === 'a' ? first.promise : Promise.resolve(false)),
    });
    const replaced = sender.send('a');
    const failed = sender.send('b');
    first.settle(true);
    // 'a' was replaced by 'b', which failed: only 'b' is still owed.
    expect(await replaced).toBe(true);
    expect(await failed).toBe(false);
  });
});
