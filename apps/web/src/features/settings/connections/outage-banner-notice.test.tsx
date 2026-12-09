/**
 * @vitest-environment jsdom
 */

import type { ConnectV2State, ReplacedApp } from '@queries/connectors';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ConnectorsOutageBanner,
  REPLACED_DISMISSAL_KEY,
} from './outage-banner';

const [connectV2, setConnectV2] = createSignal<ConnectV2State>('off');
const [replaced, setReplaced] = createSignal<readonly ReplacedApp[]>([]);
const [replacedLoading, setReplacedLoading] = createSignal(false);
const [outage, setOutage] = createSignal(false);

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({
    enabled: outage(),
    loading: false,
    payload: undefined,
  }),
}));
vi.mock('@queries/connectors', () => ({
  useConnectV2State: () => connectV2,
  useReplacedConnectors: () => ({ apps: replaced, loading: replacedLoading }),
}));

const APPS: ReplacedApp[] = [
  { slug: 'notion', name: 'Notion' },
  { slug: 'google_drive', name: 'Google Drive' },
  { slug: 'slack', name: 'Slack' },
];
const RECONNECT =
  'We replaced the service behind these connections after a long outage: Notion, Google Drive, Slack. Reconnect them.';
const OUTAGE = /upstream issue with third party AI connections/;

beforeEach(() => {
  localStorage.clear();
  setConnectV2('off');
  setReplaced([]);
  setReplacedLoading(false);
  setOutage(false);
});
afterEach(cleanup);

describe('ConnectorsOutageBanner on connect-v2', () => {
  it("names the user's apps to reconnect, never the outage", () => {
    setConnectV2('on');
    setReplaced(APPS);
    setOutage(true);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.getByRole('status').textContent).toBe(RECONNECT);
    expect(screen.queryByText(OUTAGE)).toBeNull();
  });

  it('stays dismissed everywhere and after a reload', () => {
    setConnectV2('on');
    setReplaced(APPS);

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

  it('keeps a dismissal while the list loads', () => {
    localStorage.setItem(REPLACED_DISMISSAL_KEY, 'connect-v2-reconnect');
    setConnectV2('on');
    setReplacedLoading(true);

    render(() => <ConnectorsOutageBanner dismissible />);
    setReplaced(APPS);
    setReplacedLoading(false);

    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows nothing to a user with nothing to reconnect, even in an outage', () => {
    setConnectV2('on');
    setOutage(true);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows nothing while the flag loads', () => {
    setConnectV2('loading');
    setReplaced(APPS);
    setOutage(true);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.queryByRole('status')).toBeNull();
  });
});

describe('ConnectorsOutageBanner off connect-v2', () => {
  it('shows the outage notice as before, and no reconnect notice', () => {
    setReplaced(APPS);
    setOutage(true);

    render(() => <ConnectorsOutageBanner />);

    expect(screen.getByRole('status').textContent).toMatch(OUTAGE);
    expect(screen.queryByText(/Reconnect them/)).toBeNull();
  });

  it('shows nothing without an outage', () => {
    setReplaced(APPS);

    render(() => <ConnectorsOutageBanner dismissible />);

    expect(screen.queryByRole('status')).toBeNull();
  });
});
