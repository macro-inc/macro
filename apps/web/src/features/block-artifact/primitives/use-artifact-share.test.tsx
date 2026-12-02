import type { ShareAccessTab } from '@core/component/TopBar/ShareAccessTab';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { createRoot } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useArtifactShare } from './use-artifact-share';

const mocks = vi.hoisted(() => ({
  callerIsOwner: true,
  /** The caller's team; `null` when they are on none. */
  team: null as { id: string } | null,
  setListing: vi.fn(),
  /** What the share dialog was last given, read as it opens. */
  input: undefined as undefined | (() => { accessTab?: ShareAccessTab }),
}));

const settled = (data: () => unknown) => ({
  isPending: false,
  isSuccess: true,
  get data() {
    return data();
  },
});

vi.mock('@core/component/TopBar/shareModal', () => ({
  useShareModal: (input: () => { accessTab?: ShareAccessTab }) => {
    mocks.input = input;
    return () => undefined;
  },
}));
vi.mock('@core/signal/load', () => ({ blockMetadataSignal: () => undefined }));
vi.mock('@core/signal/permissions', () => ({
  useGetPermissions: () => () => undefined,
}));
vi.mock('@core/util/currentBlockDocumentName', () => ({
  useBlockDocumentName: () => () => 'Board',
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => settled(() => mocks.team),
}));
vi.mock('../queries/shared-reads', () => ({
  useSharedReads: () =>
    settled(() => ({
      audience: 1,
      callerIsOwner: mocks.callerIsOwner,
      reads: [],
    })),
  sharesData: () => false,
}));
vi.mock('../queries/artifact', () => ({
  useArtifact: () =>
    settled(() => ({ databaseId: null, current: { declares: {} } })),
}));
vi.mock('../queries/gallery', () => ({
  useGalleryListing: () => settled(() => false),
  useSetGalleryListing: () => ({
    isPending: false,
    variables: undefined,
    mutate: mocks.setListing,
  }),
}));

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';

function galleryTab() {
  return createRoot((dispose) => {
    useArtifactShare(DOCUMENT);
    const tab = mocks.input?.().accessTab;
    dispose();
    return tab;
  });
}

describe('useArtifactShare', () => {
  beforeEach(() => {
    mocks.callerIsOwner = true;
    mocks.team = null;
    mocks.setListing.mockClear();
  });

  it('gives the owner on a team the gallery switch in the share dialog', () => {
    mocks.team = { id: 'team-1' };
    const tab = galleryTab();
    expect(tab?.label).toBe('Team gallery');

    render(() => <Dynamic component={tab?.content} />);
    fireEvent.click(
      screen.getByRole('switch', { name: 'List in your team’s gallery' })
    );

    expect(mocks.setListing).toHaveBeenCalledWith({
      documentId: DOCUMENT,
      listed: true,
    });
  });

  it('offers the gallery to nobody but an owner on a team', () => {
    mocks.team = { id: 'team-1' };
    mocks.callerIsOwner = false;
    expect(galleryTab()).toBeUndefined();

    mocks.team = null;
    mocks.callerIsOwner = true;
    expect(galleryTab()).toBeUndefined();
  });
});
