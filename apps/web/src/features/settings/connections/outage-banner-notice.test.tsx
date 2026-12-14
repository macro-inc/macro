/**
 * @vitest-environment jsdom
 */

import type { Connector, PreviousApp } from '@queries/connectors';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ConnectorsOutageBanner as Banner,
  connectionsOutage,
  type OpenSettings,
  previousAppsToReconnect,
} from './outage-banner';
import type { PromptDismissals } from './previous-apps-dismissal';

const openSettings = vi.fn<OpenSettings>();

/** The user's dismissed prompts, as the server would keep them. */
const [dismissedPrompts, setDismissedPrompts] = createSignal<readonly string[]>(
  []
);
const dismissals: PromptDismissals = {
  isDismissed: (id) => dismissedPrompts().includes(id),
  dismiss: (id) => setDismissedPrompts((ids) => [...ids, id]),
};

/** The banner, opening a fake Settings, over fake dismissals. */
function ConnectorsOutageBanner(
  props: Omit<Parameters<typeof Banner>[0], 'openSettings' | 'dismissals'>
) {
  return (
    <Banner {...props} openSettings={openSettings} dismissals={dismissals} />
  );
}

const [list, setList] = createSignal<readonly Connector[]>([]);
const [ready, setReady] = createSignal(true);
const [previous, setPrevious] = createSignal<PreviousApp[] | undefined>([]);

vi.mock('@queries/connectors', () => ({
  useConnectors: () => ({ list, ready }),
  usePreviousApps: () => ({
    get isSuccess() {
      return previous() !== undefined;
    },
    get data() {
      return previous();
    },
  }),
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

function previousApp(
  slug: string,
  name: string,
  connectable = true
): PreviousApp {
  return { slug, name, connectable };
}

const TO_RECONNECT = [
  previousApp('notion', 'Notion'),
  previousApp('google', 'Google'),
  previousApp('slack', 'Slack'),
];
const RECONNECT =
  'Reauthenticate apps from your previous setup in Settings → Integrations: Google, Notion, Slack.';
const DEFAULT_OUTAGE = /upstream issue with third party AI connections/;

beforeEach(() => {
  localStorage.clear();
  setList([]);
  setReady(true);
  setPrevious([]);
  setDismissedPrompts([]);
  openSettings.mockReset();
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

  it('names only the previous apps that can be connected again, by name', () => {
    expect(
      previousAppsToReconnect([
        ...TO_RECONNECT,
        previousApp('gmail', 'Gmail', false),
      ]).map((entry) => entry.name)
    ).toEqual(['Google', 'Notion', 'Slack']);
  });
});

describe('ConnectorsOutageBanner', () => {
  it('points to the previous apps to reconnect', () => {
    setPrevious(TO_RECONNECT);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.getByRole('status').textContent).toBe(RECONNECT);
  });

  it('leaves the previous apps to the card on Integrations', () => {
    setPrevious(TO_RECONNECT);

    render(() => <ConnectorsOutageBanner previousApps={false} />);

    expect(screen.queryByRole('status')).toBeNull();
  });

  it('says nothing of connections the server still lists as needing reconnect', () => {
    setList([
      connector('notion', 'Notion', { notices: [{ kind: 'mustReconnect' }] }),
    ]);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.queryByRole('status')).toBeNull();
  });

  it('keeps the reconnect notice dismissed everywhere and after a reload', () => {
    setPrevious(TO_RECONNECT);

    render(() => (
      <>
        <ConnectorsOutageBanner dismissible />
        <ConnectorsOutageBanner />
      </>
    ));
    expect(screen.getAllByRole('status')).toHaveLength(2);

    fireEvent.click(screen.getAllByRole('button', { name: 'Dismiss' })[0]);

    expect(screen.queryByRole('status')).toBeNull();
    cleanup();
    render(() => <ConnectorsOutageBanner dismissible />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('keeps the reconnect notice dismissed after visiting Integrations', () => {
    setPrevious(TO_RECONNECT);
    render(() => <ConnectorsOutageBanner dismissible />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    cleanup();

    render(() => <ConnectorsOutageBanner previousApps={false} />);
    cleanup();

    render(() => <ConnectorsOutageBanner dismissible />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('keeps the reconnect notice dismissed as its apps are reconnected', () => {
    setPrevious(TO_RECONNECT);
    render(() => <ConnectorsOutageBanner dismissible />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));

    setPrevious(TO_RECONNECT.slice(1));

    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows the reconnect notice again when another app needs it', () => {
    setPrevious(TO_RECONNECT.slice(0, 1));
    render(() => <ConnectorsOutageBanner dismissible />);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(screen.queryByRole('status')).toBeNull();

    setPrevious(TO_RECONNECT);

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
    setPrevious(undefined);
    setList([connector('jira', 'Jira', { notices: [{ kind: 'outage' }] })]);
    render(() => <ConnectorsOutageBanner dismissible />);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('opens the previous apps card on Integrations, on its first Reauthenticate', () => {
    setPrevious(TO_RECONNECT);
    render(() => <ConnectorsOutageBanner dismissible />);

    fireEvent.click(screen.getByRole('button', { name: RECONNECT }));

    expect(openSettings).toHaveBeenCalledWith('Connected', {
      target: 'previous-apps',
      focusSelector: 'ul button',
    });
  });

  it('opens Integrations from the outage notice', () => {
    setList([connector('jira', 'Jira', { notices: [{ kind: 'outage' }] })]);
    render(() => <ConnectorsOutageBanner />);

    fireEvent.click(screen.getByRole('button', { name: DEFAULT_OUTAGE }));

    expect(openSettings).toHaveBeenCalledWith('Connected');
  });

  it('links nowhere on Integrations itself', () => {
    setList([connector('jira', 'Jira', { notices: [{ kind: 'outage' }] })]);
    render(() => <Banner previousApps={false} />);

    expect(screen.getByRole('status')).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
  });
});
