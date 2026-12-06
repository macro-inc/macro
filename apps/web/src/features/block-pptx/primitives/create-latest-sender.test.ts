import { expect, it } from 'vitest';
import { createLatestSender } from './create-latest-sender';

/** A send whose calls settle only when the test says so. */
function controlledSend() {
  const sent: string[] = [];
  const settles: Array<() => void> = [];
  const send = (value: string) => {
    sent.push(value);
    return new Promise<void>((resolve) => settles.push(resolve));
  };
  const settleNext = async () => {
    settles.shift()?.();
    await Promise.resolve();
    await Promise.resolve();
  };
  return { sent, send, settleNext };
}

it('sends the first value at once, without waiting for a quiet period', () => {
  const { sent, send } = controlledSend();
  const sender = createLatestSender(send, () => {});
  sender.push('a');
  expect(sent).toEqual(['a']);
});

it('collapses values typed during a send to the latest, sent when it settles', async () => {
  const { sent, send, settleNext } = controlledSend();
  const sender = createLatestSender(send, () => {});
  sender.push('a');
  sender.push('ab');
  sender.push('abc');
  expect(sent).toEqual(['a']);
  await settleNext();
  expect(sent).toEqual(['a', 'abc']);
  await settleNext();
  const flushed = sender.flush();
  await flushed;
  expect(sent).toEqual(['a', 'abc']);
});

it('keeps sending after a failed send and reports the failure', async () => {
  const sent: string[] = [];
  const errors: unknown[] = [];
  const sender = createLatestSender(
    async (value: string) => {
      sent.push(value);
      if (value === 'bad') throw new Error('refused');
    },
    (error) => errors.push(error)
  );
  sender.push('bad');
  sender.push('good');
  await sender.flush();
  expect(sent).toEqual(['bad', 'good']);
  expect(errors).toHaveLength(1);
});
