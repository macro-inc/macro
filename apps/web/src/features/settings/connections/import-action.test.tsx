/** @vitest-environment jsdom */
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot, createSignal, Show } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { connectorDescription, ImportAction } from './import-action';

const access = vi.hoisted(() => ({ allowed: true }));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => access.allowed,
}));

// A rollout flag the test can flip while the action stays mounted.
const flag = createRoot(() => createSignal(false));
vi.mock('@app/features/connector-import/primitives/import-flags', () => ({
  useImportFlags: () => () => flag[0](),
}));

// Stands in for the lazily loaded import dialog host.
vi.mock('@core/util/lazyNamed', () => ({
  lazyNamed:
    () =>
    (props: {
      open: boolean;
      config: { action: string; providers: { name: string }[] };
    }) => (
      <Show when={props.open}>
        <div role="dialog" aria-label={props.config.action}>
          {props.config.providers.map((provider) => provider.name).join(', ')}
        </div>
      </Show>
    ),
}));
vi.mock('@app/features/connector-import/connector-import-dialog', () => ({}));

afterEach(() => {
  cleanup();
  access.allowed = true;
  flag[1](false);
});

it('opens the importer for just the chosen app', async () => {
  render(() => <ImportAction appSlug="jira" name="Jira" />);
  fireEvent.click(screen.getByRole('button', { name: 'Import from Jira' }));
  const dialog = await screen.findByRole('dialog', { name: 'Import tasks' });
  expect(dialog.textContent).toBe('Jira');
});

it('names the provider in the importer as its row does', async () => {
  // The connector's REST-only Notion provider has the slug `notion`.
  render(() => <ImportAction appSlug="notion" name="Notion API" />);
  fireEvent.click(
    screen.getByRole('button', { name: 'Import from Notion API' })
  );
  const dialog = await screen.findByRole('dialog');
  expect(dialog.textContent).toBe('Notion API');
});

it('offers no import for apps Macro cannot import from', () => {
  render(() => <ImportAction appSlug="zoom" name="Zoom" />);
  expect(screen.queryByRole('button', { name: 'Import from Zoom' })).toBeNull();
});

it('withholds the CRM import from a member whose CRM access is off', () => {
  render(() => <ImportAction appSlug="hubspot" name="HubSpot" />);
  expect(
    screen.getByRole('button', { name: 'Import from HubSpot' })
  ).toBeTruthy();
  cleanup();

  access.allowed = false;
  render(() => (
    <>
      <ImportAction appSlug="hubspot" name="HubSpot" />
      <ImportAction appSlug="jira" name="Jira" />
    </>
  ));
  expect(
    screen.queryByRole('button', { name: 'Import from HubSpot' })
  ).toBeNull();
  expect(screen.getByRole('button', { name: 'Import from Jira' })).toBeTruthy();
  expect(connectorDescription('hubspot', 'HubSpot', () => true)).toBe(
    'Agents can use HubSpot when you ask them to. Nothing is copied into Macro.'
  );
});

it('follows the ClickUp rollout flag while mounted', async () => {
  const button = () =>
    screen.queryByRole('button', { name: 'Import from ClickUp' });
  render(() => <ImportAction appSlug="clickup" name="ClickUp" />);
  expect(button()).toBeNull();

  flag[1](true);
  expect(button()).toBeTruthy();
  fireEvent.click(button() as HTMLElement);
  expect(
    (await screen.findByRole('dialog', { name: 'Import tasks' })).textContent
  ).toBe('ClickUp');

  // Withdrawn while open: the importer closes and stays closed.
  flag[1](false);
  expect(button()).toBeNull();
  expect(screen.queryByRole('dialog')).toBeNull();
  flag[1](true);
  expect(button()).toBeTruthy();
  expect(screen.queryByRole('dialog')).toBeNull();
});
