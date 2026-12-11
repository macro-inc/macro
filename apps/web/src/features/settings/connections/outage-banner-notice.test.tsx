/**
 * @vitest-environment jsdom
 */

import type { Connector } from '@queries/connectors';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ConnectorsOutageBanner,
  connectionsOutage,
  connectionsToReconnect,
  REPLACED_DISMISSAL_KEY,
} from './outage-banner';

const [list, setList] = createSignal<readonly Connector[]>([]);
const [ready, setReady] = createSignal(true);

vi.mock('@queries/connectors', () => ({
  useConnectors: () => ({ list, ready }),
}));

function connector(
  slug: string,
  name: string,
  extra: Partial<Connector> = {}
): Connector {
  return {
    key: `app/${slug}`,
    target: { type: 'app', slug },
    name,
    status: 'connected',
    connectable: true,
    mcp: true,
    api: false,
    importAvailable: false,
    source: 'macro',
    ...extra,
  };
}

const MUST = [{ kind: 'mustReconnect' }] as const;
const TO_RECONNECT = [
  connector('notion', 'Notion', { notices: [...MUST] }),
  connector('google_drive', 'Google Drive', { notices: [...MUST] }),
  connector('slack', 'Slack', { notices: [...MUST] }),
];
const RECONNECT =
  'Reconnect these apps to keep using them: Google Drive, Notion, Slack.';
const DEFAULT_OUTAGE = /upstream issue with third party AI connections/;

beforeEach(() => {
  localStorage.clear();
  setList([]);
  setReady(true);
});
afterEach(cleanup);

describe('what the banners read off the list', () => {
  it('finds the first outage copy, keyed by it', () => {
    expect(connectionsOutage([connector('linear', 'Linear')])).toBeUndefined();
    expect(
      connectionsOutage([
        connector('linear', 'Linear', { notices: [{ kind: 'outage' }] }),
        connector('jira', 'Jira', {
          notices: [{ kind: 'outage', message: 'Down for a bit.' }],
        }),
      ])
    ).toEqual({
      id: 'connections-outage:Down for a bit.',
      message: 'Down for a bit.',
    });
  });

  it('lists only connections that must and can be made again, by name', () => {
    const cannot = connector('asana', 'Asana', {
      notices: [...MUST],
      connectable: false,
    });
    const nudged = connector('figma', 'Figma', {
      notices: [{ kind: 'upgradeAvailable' }],
    });
    expect(
      connectionsToReconnect([...TO_RECONNECT, cannot, nudged]).map(
        (entry) => entry.name
      )
    ).toEqual(['Google Drive', 'Notion', 'Slack']);
  });
});

describe('ConnectorsOutageBanner', () => {
  it('names the apps to reconnect', () => {
    setList(TO_RECONNECT);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.getByRole('status').textContent).toBe(RECONNECT);
  });

  it('keeps the reconnect notice dismissed everywhere and after a reload', () => {
    setList(TO_RECONNECT);

    render(() => (
      <>
        <ConnectorsOutageBanner dismissible />
        <ConnectorsOutageBanner />
      </>
    ));
    expect(screen.getAllByRole('status')).toHaveLength(2);

    fireEvent.click(screen.getAllByRole('button', { name: 'Dismiss' })[0]);

    expect(screen.queryByRole('status')).toBeNull();
    expect(localStorage.getItem(REPLACED_DISMISSAL_KEY)).not.toBeNull();
    cleanup();
    render(() => <ConnectorsOutageBanner dismissible />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows the reconnect notice again when another app needs it', () => {
    setList(TO_RECONNECT.slice(0, 1));
    render(() => <ConnectorsOutageBanner dismissible />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(screen.queryByRole('status')).toBeNull();

    setList(TO_RECONNECT);

    expect(screen.getByRole('status').textContent).toBe(RECONNECT);
  });

  it("shows the server's outage copy, or the default copy", () => {
    setList([
      connector('jira', 'Jira', {
        notices: [{ kind: 'outage', message: 'Jira is slow today.' }],
      }),
    ]);
    render(() => <ConnectorsOutageBanner />);
    expect(screen.getByRole('status').textContent).toBe('Jira is slow today.');
    cleanup();

    setList([connector('jira', 'Jira', { notices: [{ kind: 'outage' }] })]);
    render(() => <ConnectorsOutageBanner />);
    expect(screen.getByRole('status').textContent).toMatch(DEFAULT_OUTAGE);
  });

  it('lets only a dismissible outage notice be dismissed', () => {
    setList([connector('jira', 'Jira', { notices: [{ kind: 'outage' }] })]);

    render(() => <ConnectorsOutageBanner />);

    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull();
  });

  it('shows nothing without notices, or before the list loads', () => {
    setList([connector('linear', 'Linear')]);
    render(() => <ConnectorsOutageBanner dismissible />);
    expect(screen.queryByRole('status')).toBeNull();
    cleanup();

    setReady(false);
    setList(TO_RECONNECT);
    render(() => <ConnectorsOutageBanner dismissible />);
    expect(screen.queryByRole('status')).toBeNull();
  });
});
