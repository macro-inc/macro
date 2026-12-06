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
});
