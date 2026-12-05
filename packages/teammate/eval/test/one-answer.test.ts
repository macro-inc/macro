import { expect, test } from 'bun:test';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { AlreadyAnswered } from '../../behavior/capabilities/chat/receipts.ts';
import { ownerDm, seed } from '../fixtures/common.ts';
import { postMessage } from '../world/chat.ts';
import { worldContext } from '../world/index.ts';
import { doLater } from '../world/self.ts';
import { makeWorld, type WorldContext } from '../world/state.ts';

/** A world of its own, as a run's scripts get it; nothing here touches the browser. */
const contextIn = (replying?: string): WorldContext => {
  const directory = mkdtempSync(join(tmpdir(), 'one-answer-'));
  const world = makeWorld(join(directory, 'world'), {
    seed: seed(replying === undefined ? {} : { replying }),
    root: '/agent',
    environment: {},
  });
  return worldContext(world, {
    runDirectory: directory,
    endpoint: 'http://127.0.0.1:9',
    bridge: { url: 'http://127.0.0.1:9', token: '' },
  });
};

test('a reply run answers once in a place, as the real chat holds it', async () => {
  const context = contextIn(ownerDm);
  await postMessage(context, {
    channelId: ownerDm,
    text: 'Pricing, status, support.',
  });
  await expect(
    postMessage(context, { channelId: ownerDm, text: 'Same again.' })
  ).rejects.toBeInstanceOf(AlreadyAnswered);
  // A task's "on it" is that one answer too: after a post, it isn't posted.
  expect(
    await doLater(context, {
      task: 'x',
      label: 'x',
      channelId: ownerDm,
      ack: 'On it.',
    })
  ).toMatchObject({ ack: 'none' });
});

test('outside a reply run, posting twice is fine', async () => {
  const context = contextIn();
  await postMessage(context, { channelId: ownerDm, text: 'One.' });
  await postMessage(context, { channelId: ownerDm, text: 'Two.' });
  expect(context.world.effects()).toHaveLength(2);
});
