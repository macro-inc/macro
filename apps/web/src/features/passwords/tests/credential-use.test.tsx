import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err } from 'neverthrow';
import { afterEach, expect, it, vi } from 'vitest';
import { CredentialUseRow } from '../components/item-detail';
import {
  type PasswordSource,
  PasswordsProvider,
} from '../context/passwords-context';
import type { PasswordItem } from '../core/types';
import { createVault, type VaultController } from '../primitives/vault';
import { createFakePasswordSource } from './fake-source';
import { FIXTURE_SCOPE, noImport } from './fixture-scope';

afterEach(cleanup);

const PINNED: PasswordItem = {
  id: '019a0000-0000-7000-8000-000000000101',
  teamId: 'fixture-team',
  name: 'Slack bot token',
  kind: 'api',
  url: null,
  folderId: null,
  favorite: false,
  version: 1,
  hasTotp: false,
  shared: false,
  shareCount: 0,
  sharedWithTeam: true,
  canManage: true,
  canEdit: true,
  credentialUse: { hosts: ['slack.com'], scheme: 'bearer' },
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  lastUsedAt: null,
};

const VALUES = { username: '', password: '', notes: '', fields: [] };

function mountVault(source: PasswordSource) {
  let controller: VaultController | undefined;
  function Probe() {
    controller = createVault();
    return null;
  }
  render(() => (
    <QueryClientProvider
      client={
        new QueryClient({ defaultOptions: { queries: { retry: false } } })
      }
    >
      <PasswordsProvider
        value={{
          scope: FIXTURE_SCOPE,
          source,
          recipients: () => [],
          recipientsLoading: () => false,
          recipientsError: () => false,
          writeClipboard: async () => {},
          displayName: (accountId) => accountId,
          ...noImport(),
        }}
      >
        <Probe />
      </PasswordsProvider>
    </QueryClientProvider>
  ));
  if (!controller) throw new Error('Fixture controller missing');
  return controller;
}

it('shows the pinned hosts with a bearer scheme and clears only after confirming', async () => {
  const onClear = vi.fn(async () => true);
  render(() => (
    <CredentialUseRow
      use={{ hosts: ['slack.com'], scheme: 'bearer' }}
      canClear
      onClear={onClear}
    />
  ));
  expect(
    screen.getByText('Agents may send this to: slack.com (Bearer)')
  ).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Clear agent hosts' }));
  expect(onClear).not.toHaveBeenCalled();
  expect(
    screen.getByText(
      'Stop agents sending this to these hosts. The next agent to use it pins new hosts.'
    )
  ).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: 'Clear' }));
  await waitFor(() => expect(onClear).toHaveBeenCalledTimes(1));
  await waitFor(() =>
    expect(
      screen.queryByRole('group', { name: 'Clear agent hosts' })
    ).toBeNull()
  );
});

it('names a header scheme by its header and hides Clear without edit access', () => {
  render(() => (
    <CredentialUseRow
      use={{ hosts: ['api.example.com'], scheme: { header: 'X-Api-Key' } }}
      canClear={false}
      onClear={vi.fn(async () => true)}
    />
  ));
  expect(
    screen.getByText('Agents may send this to: api.example.com (X-Api-Key)')
  ).toBeTruthy();
  expect(screen.queryByRole('button', { name: /Clear/ })).toBeNull();
});

it('clears the pin and shows the refreshed item without it', async () => {
  const source = createFakePasswordSource([{ item: PINNED, values: VALUES }]);
  const clear = vi.spyOn(source, 'clearCredentialUse');
  const vault = mountVault(source);
  await waitFor(() => expect(vault.loadedItems()).toHaveLength(1));
  vault.select(PINNED);
  expect(vault.selected()?.credentialUse).toEqual(PINNED.credentialUse);

  expect(await vault.clearCredentialUse()).toBe(true);

  expect(clear).toHaveBeenCalledWith(PINNED.id);
  expect(vault.selected()?.credentialUse).toBeNull();
  expect(vault.failure()).toBeUndefined();
});

it('never asks to clear a pin the viewer cannot edit', async () => {
  const viewOnly = { ...PINNED, canEdit: false, canManage: false };
  const source = createFakePasswordSource([{ item: viewOnly, values: VALUES }]);
  const clear = vi.spyOn(source, 'clearCredentialUse');
  const vault = mountVault(source);
  await waitFor(() => expect(vault.loadedItems()).toHaveLength(1));
  vault.select(viewOnly);

  expect(await vault.clearCredentialUse()).toBeUndefined();

  expect(clear).not.toHaveBeenCalled();
  expect(vault.selected()?.credentialUse).toEqual(PINNED.credentialUse);
});

it('keeps the pin and shows the failure when the vault refuses the clear', async () => {
  const source = createFakePasswordSource([{ item: PINNED, values: VALUES }]);
  vi.spyOn(source, 'clearCredentialUse').mockResolvedValue(err('forbidden'));
  const vault = mountVault(source);
  await waitFor(() => expect(vault.loadedItems()).toHaveLength(1));
  vault.select(PINNED);

  expect(await vault.clearCredentialUse()).toBe(false);

  expect(vault.failure()).toBe('forbidden');
  expect(vault.selected()?.credentialUse).toEqual(PINNED.credentialUse);
});
