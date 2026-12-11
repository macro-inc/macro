import type { CatalogApp } from '@queries/connectors';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { NotConnectableCatalogRow } from './catalog-rows';
import { RowNotices } from './row-notices';

afterEach(cleanup);

describe('row notices', () => {
  it('shows one line per notice, each in its tone', () => {
    const { container } = render(() => (
      <RowNotices
        app="Linear"
        notices={[
          { kind: 'outage' },
          { kind: 'upgradeAvailable', message: 'Move to the new Linear.' },
        ]}
      />
    ));
    expect(
      screen.getByText('Linear is having problems right now. Calls may fail.')
    ).toBeTruthy();
    expect(screen.getByText('Move to the new Linear.')).toBeTruthy();
    expect(
      [...container.querySelectorAll('[data-notice]')].map(
        (line) => (line as HTMLElement).dataset.notice
      )
    ).toEqual(['outage', 'upgradeAvailable']);
  });

  it('renders nothing without notices', () => {
    const { container } = render(() => (
      <RowNotices app="Linear" notices={[]} />
    ));
    expect(container.textContent).toBe('');
  });
});

describe('a catalog app that can’t be connected', () => {
  const entry: CatalogApp = {
    key: 'app/linear',
    slug: 'linear',
    name: 'Linear',
    description: 'Issue tracking',
    iconUrl: null,
    categories: [],
    products: [],
    availability: 'unavailable',
    source: 'macro',
  };

  it('is listed greyed with why, and offers no way to connect', () => {
    render(() => <NotConnectableCatalogRow entry={entry} />);
    expect(screen.getAllByText('Unavailable').length).toBeGreaterThan(0);
    expect(
      screen.getByText('Linear can’t be connected right now.')
    ).toBeTruthy();
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('says the catalog’s text when it sends some', () => {
    render(() => (
      <NotConnectableCatalogRow
        entry={{
          ...entry,
          notices: [{ kind: 'unavailable', message: 'Coming back soon.' }],
        }}
      />
    ));
    expect(screen.getByText('Coming back soon.')).toBeTruthy();
  });

  it('is temporarily unavailable when an outage stops it', () => {
    render(() => (
      <NotConnectableCatalogRow
        entry={{ ...entry, notices: [{ kind: 'outage' }] }}
      />
    ));
    expect(
      screen.getAllByText('Temporarily unavailable').length
    ).toBeGreaterThan(0);
    expect(screen.queryByRole('button')).toBeNull();
  });

  it('names its provider beside the notice', () => {
    render(() => (
      <NotConnectableCatalogRow entry={{ ...entry, source: 'nango' }} />
    ));
    expect(screen.getAllByText('Nango').length).toBeGreaterThan(0);
    expect(
      screen.getByText('Linear can’t be connected right now.')
    ).toBeTruthy();
  });
});
