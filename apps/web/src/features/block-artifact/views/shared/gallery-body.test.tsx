import { fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type {
  ArtifactItem,
  ArtifactsPageModel,
  ArtifactsStatus,
  ArtifactsTab,
} from '../../core/gallery';
import { ArtifactsTabs } from './artifacts-tabs';
import { GalleryBody } from './gallery-body';

const SHARED: ArtifactItem = {
  documentId: 'a',
  name: 'Pipeline board',
  ownerId: 'ava',
  ownerName: 'Ava',
  updatedAt: '2026-12-01T09:00:00.000Z',
  mine: false,
};

function model(args: {
  status?: ArtifactsStatus;
  items?: ArtifactItem[];
  teamTab?: boolean;
}) {
  const [tab, setTab] = createSignal<ArtifactsTab>('all');
  const [search, setSearch] = createSignal('');
  const all = args.items ?? [];
  const inTab = () =>
    all.filter((item) =>
      tab() === 'yours' ? item.mine : tab() === 'shared' ? !item.mine : true
    );
  const page: ArtifactsPageModel = {
    status: () => args.status ?? 'ready',
    tabs: () =>
      (['all', 'yours', 'shared', 'team'] as const)
        .filter((id) => id !== 'team' || args.teamTab)
        .map((id) => ({ id, count: 0 })),
    tab,
    setTab,
    items: () =>
      inTab().filter((item) =>
        item.name.toLowerCase().includes(search().toLowerCase())
      ),
    tabTotal: () => inTab().length,
    total: () => all.length,
    search,
    setSearch,
    retry: vi.fn(),
    remixingId: () => undefined,
    open: vi.fn(),
    remix: vi.fn(),
    askAgent: vi.fn(),
  };
  return page;
}

function renderPage(page: ArtifactsPageModel) {
  render(() => (
    <>
      <ArtifactsTabs model={page} />
      <GalleryBody model={page} skeleton={<p>Loading</p>}>
        <p>Entries</p>
      </GalleryBody>
    </>
  ));
}

describe('the Artifacts page body', () => {
  it('tells someone with no artifacts to ask an agent for one', () => {
    const page = model({});
    renderPage(page);

    expect(screen.getByText('No artifacts yet')).toBeTruthy();
    expect(screen.queryByText(/join a team/i)).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Ask an agent' }));
    expect(page.askAgent).toHaveBeenCalledOnce();
  });

  it('says what belongs on an empty tab', () => {
    const page = model({ items: [SHARED] });
    renderPage(page);
    expect(screen.getByText('Entries')).toBeTruthy();

    fireEvent.click(screen.getByRole('radio', { name: /Yours/ }));
    expect(screen.getByText('You haven’t made an artifact yet')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Ask an agent' })).toBeTruthy();

    fireEvent.click(screen.getByRole('radio', { name: /Shared with you/ }));
    expect(screen.getByText('Entries')).toBeTruthy();
  });

  it('shows the team gallery tab only for someone on a team', () => {
    renderPage(model({ items: [SHARED] }));
    expect(screen.queryByRole('radio', { name: /Team gallery/ })).toBeNull();
  });

  it('says when the search matches nothing', () => {
    const page = model({ items: [SHARED] });
    renderPage(page);
    page.setSearch('burndown');
    expect(screen.getByText('No artifacts match')).toBeTruthy();
  });

  it('offers Retry when the artifacts can’t be read', () => {
    const page = model({ status: 'error' });
    renderPage(page);
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(page.retry).toHaveBeenCalledOnce();
  });
});
