/** @vitest-environment jsdom */
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ImportJob } from '../core/import-job';
import { ImportJobsTray } from './import-jobs-tray';

afterEach(cleanup);

function tray(
  jobs: ImportJob[],
  handlers: { onOpen?: () => void; onReconnect?: () => void } = {}
) {
  render(() => (
    <ImportJobsTray
      jobs={jobs}
      expanded
      onExpandedChange={vi.fn()}
      onOpen={handlers.onOpen ?? vi.fn()}
      onDismiss={vi.fn()}
      onReconnect={handlers.onReconnect ?? vi.fn()}
    />
  ));
}

describe('import jobs tray', () => {
  it('leaves the keyboard where it was when an import is dismissed', async () => {
    const user = userEvent.setup();
    const [jobs, setJobs] = createSignal<ImportJob[]>([
      {
        key: 'jira:failed:1',
        source: 'jira',
        phase: { kind: 'failed', errorKind: null },
        sessionId: undefined,
        dismissable: true,
      },
    ]);
    render(() => (
      <>
        <input aria-label="Search" />
        <ImportJobsTray
          jobs={jobs()}
          expanded
          onExpandedChange={vi.fn()}
          onOpen={vi.fn()}
          onDismiss={(job) =>
            setJobs((current) => current.filter((j) => j.key !== job.key))
          }
          onReconnect={vi.fn()}
        />
      </>
    ));
    const field = screen.getByRole('textbox', { name: 'Search' });
    field.focus();

    await user.click(
      screen.getByRole('button', { name: 'Dismiss the Jira import' })
    );
    expect(screen.queryByRole('region', { name: 'Imports' })).toBeNull();
    expect(document.activeElement).toBe(field);
  });

  it('counts the files an Autodesk Fusion plan has found', () => {
    tray([
      {
        key: 'fusion:running:1',
        source: 'fusion',
        phase: { kind: 'scanning', found: 3 },
        sessionId: undefined,
        dismissable: false,
      },
    ]);
    const row = screen.getByRole('listitem', { name: 'Autodesk Fusion' });
    expect(within(row).getByText('Reading 3 files')).toBeTruthy();
  });

  it('says why an import failed, with no progress ring', () => {
    tray([
      {
        key: 'notion:failed:1',
        source: 'notion',
        phase: { kind: 'failed', errorKind: 'connection_unavailable' },
        sessionId: undefined,
        dismissable: true,
      },
    ]);
    const row = screen.getByRole('listitem', { name: 'Notion' });
    expect(within(row).getByText('Failed: couldn’t use Notion')).toBeTruthy();
    expect(within(row).queryByRole('progressbar')).toBeNull();
    // Nothing is moving, so the pill has no ring either.
    expect(
      screen
        .getByRole('button', { name: 'Hide imports' })
        .querySelector('svg circle')
    ).toBeNull();
    expect(
      within(row).getByRole('button', { name: 'Dismiss the Notion import' })
    ).toBeTruthy();
  });

  it('keeps the plain label when the failure has no reason', () => {
    tray([
      {
        key: 'jira:failed:1',
        source: 'jira',
        phase: { kind: 'failed', errorKind: null },
        sessionId: undefined,
        dismissable: true,
      },
    ]);
    expect(screen.getByText('Import failed')).toBeTruthy();
  });
});

describe('a failed import offers what to do next', () => {
  it('offers to reconnect a lost connection', () => {
    const onReconnect = vi.fn();
    tray(
      [
        {
          key: 'notion:failed:1',
          source: 'notion',
          phase: { kind: 'failed', errorKind: 'access_lost' },
          sessionId: 'session-1',
          dismissable: true,
        },
      ],
      { onReconnect }
    );
    fireEvent.click(screen.getByRole('button', { name: 'Reconnect Notion' }));
    expect(onReconnect).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'View details' })).toBeNull();
  });

  it('opens the review for any other failure', () => {
    const onOpen = vi.fn();
    tray(
      [
        {
          key: 'jira:failed:1',
          source: 'jira',
          phase: { kind: 'failed', errorKind: 'rate_limited' },
          sessionId: 'session-1',
          dismissable: true,
        },
      ],
      { onOpen }
    );
    fireEvent.click(screen.getByRole('button', { name: 'View details' }));
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: /Reconnect/ })).toBeNull();
  });
});

describe('finished import labels', () => {
  it('says what a finished import wrote', () => {
    for (const [outcome, label] of [
      [{ kind: 'all' }, 'Imported'],
      [{ kind: 'nothing' }, 'Nothing imported'],
      [{ kind: 'some', problems: 1 }, 'Imported with 1 problem'],
      [{ kind: 'some', problems: 3 }, 'Imported with 3 problems'],
      [{ kind: 'some', problems: null }, 'Imported with some problems'],
    ] as const) {
      cleanup();
      tray([
        {
          key: 'notion:completed:1',
          source: 'notion',
          phase: { kind: 'completed', outcome },
          sessionId: undefined,
          dismissable: true,
        },
      ]);
      const row = screen.getByRole('listitem', { name: 'Notion' });
      expect(
        row.querySelector('[data-slot="item-description"]')?.textContent
      ).toBe(label);
    }
  });
});

describe('failed import labels', () => {
  it('stay short enough for two lines beside the row actions', () => {
    for (const errorKind of [
      'not_found',
      'forbidden',
      'access_lost',
      'connection_unavailable',
      'not_connected',
      'rate_limited',
      'unreachable',
      'usage_refused',
      'interrupted',
      'internal',
      null,
    ] as const) {
      cleanup();
      tray([
        {
          key: `notion:failed:${errorKind}`,
          source: 'notion',
          phase: { kind: 'failed', errorKind },
          sessionId: undefined,
          dismissable: true,
        },
      ]);
      const row = screen.getByRole('listitem', { name: 'Notion' });
      const label = row.querySelector('[data-slot="item-description"]');
      expect(
        label?.textContent?.length ?? 0,
        String(errorKind)
      ).toBeLessThanOrEqual(40);
    }
  });
});
