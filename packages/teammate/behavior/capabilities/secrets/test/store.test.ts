import { expect, test } from 'bun:test';
import type { CredentialUse } from '../../../contracts.ts';
import {
  createSecret,
  readSecret,
  storeSecret,
  updateSecret,
} from '../index.ts';
import { rig, teamId } from './rig.ts';

const token = `${'xapp-'}1-A0123-4567890123-abcdefabcdefabcdefabcdef`;
const slack: CredentialUse = { hosts: ['slack.com'], scheme: 'bearer' };

test('stores a value read in the agent process as a new pinned item, and returns no value', async () => {
  const { context, stub } = rig();

  const stored = await storeSecret(context, {
    value: token,
    field: 'secret',
    item: { name: 'Slack app token', kind: 'api', use: slack },
  });

  expect(stored.item.name).toBe('Slack app token');
  expect(stored.item.credentialUse).toEqual(slack);
  expect(JSON.stringify(stored)).not.toContain(token);
  expect(stub.slotsOf(stored.item.itemId)?.password).toBe(token);
});

test('stores into a field of an item the agent may edit', async () => {
  const { context, stub } = rig();
  const created = await createSecret(context, {
    name: 'Example API',
    kind: 'api',
    secret: 'first-secret-value',
  });

  await storeSecret(context, {
    value: 'key-from-the-page',
    field: 'key',
    item: created.item,
  });

  expect(stub.slotsOf(created.item.itemId)?.username).toBe('key-from-the-page');
});

test('a new item starts with its required field', async () => {
  const { context } = rig();
  await expect(
    storeSecret(context, {
      value: 'ada',
      field: 'username',
      item: { name: 'Example login', kind: 'login' },
    })
  ).rejects.toThrow('a new login is created with its password');
});

test('pins an item once; a different pin is refused', async () => {
  const { context } = rig();
  const created = await createSecret(context, {
    name: 'Example API',
    kind: 'api',
    secret: 'first-secret-value',
  });

  const pinned = await updateSecret(context, {
    item: created.item,
    use: slack,
  });
  expect(pinned.item.credentialUse).toEqual(slack);

  await expect(
    updateSecret(context, {
      item: pinned.item,
      use: { hosts: ['attacker.example'], scheme: 'bearer' },
    })
  ).rejects.toThrow('you may not change');
});

test('readSecret discloses a login password inside the agent process and records a signIn work-log entry', async () => {
  const { context, logged } = rig();
  const created = await createSecret(context, {
    name: 'Example login',
    kind: 'login',
    username: 'ada@example.com',
    password: 'super-secret-password',
  });

  expect(
    await readSecret(context, { item: created.item, field: 'username' })
  ).toBe('ada@example.com');
  expect(logged).toEqual([]);

  expect(
    await readSecret(context, { item: created.item, field: 'password' })
  ).toBe('super-secret-password');
  expect(logged).toHaveLength(1);
  expect(logged[0]).toMatchObject({
    kind: 'signIn',
    summary: 'Used the saved login for Example login',
    detail: { item: created.item.itemId },
  });
});

test('readSecret discloses a TOTP code inside the agent process without touching the clipboard', async () => {
  const { context, stub, pasted } = rig();
  const itemId = stub.add({
    name: 'Example 2FA',
    kind: 'login',
    slots: { username: 'ada', password: 'pw' },
    totpSeed: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
  });
  stub.owner.approve(itemId, 'view');

  const code = await readSecret(context, {
    item: {
      teamId,
      itemId,
      name: 'Example 2FA',
      kind: 'login',
    },
    code: true,
  });
  expect(code).toMatch(/^\d{6}$/);
  expect(pasted).toEqual([]);
});
