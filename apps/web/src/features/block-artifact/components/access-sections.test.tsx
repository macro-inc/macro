import type { RefreshesResponse } from '@service-storage/generated/schemas/refreshesResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ArtifactAccessTab } from './access-tab';

const mocks = vi.hoisted(() => ({
  reads: undefined as SharedReadsResponse | undefined,
  refreshes: undefined as RefreshesResponse | undefined,
  /** The caller's team; `null` when they are on none. */
  team: null as { id: string } | null,
  listed: false,
  setListing: vi.fn(),
  /** The artifact's own database, when it keeps one. */
  databaseId: undefined as string | undefined,
}));

const settled = (data: () => unknown) => ({
  get isSuccess() {
    return data() !== undefined;
  },
  get data() {
    return data();
  },
});

vi.mock('../queries/shared-reads', () => ({
  useSharedReads: () => settled(() => mocks.reads),
  useSharedReadActions: () => ({
    refresh: { isPending: false, mutateAsync: async () => undefined },
    revoke: { isPending: false, mutateAsync: async () => undefined },
  }),
  sharesData: () => false,
}));
vi.mock('../queries/refresh', () => ({
  useRefreshes: () => settled(() => mocks.refreshes),
  useRefreshActions: () => ({
    revoke: { isPending: false, mutateAsync: async () => undefined },
  }),
}));
vi.mock('../queries/artifact', () => ({
  useArtifact: () => ({
    get isSuccess() {
      return mocks.databaseId !== undefined;
    },
    get data() {
      return {
        databaseId: mocks.databaseId,
        current: { declares: { database: mocks.databaseId } },
      };
    },
  }),
}));
vi.mock('../queries/consent', () => ({
  useViewerConsent: () => ({
    granted: () => true,
    allow: async () => undefined,
    withdraw: async () => undefined,
  }),
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isSuccess: true,
    get data() {
      return mocks.team;
    },
  }),
}));
vi.mock('../queries/gallery', () => ({
  useGalleryListing: () => settled(() => mocks.listed),
  useSetGalleryListing: () => ({
    isPending: false,
    variables: undefined,
    mutate: mocks.setListing,
  }),
}));
vi.mock('./approve-refresh-dialog', () => ({ openApproveRefresh: vi.fn() }));
vi.mock('./approve-shared-read-dialog', () => ({
  openApproveSharedRead: vi.fn(),
}));

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';
const OWNER = { userId: 'macro|owner@example.com', name: 'Ada' };

function waiting(callerIsOwner: boolean) {
  mocks.reads = {
    audience: 3,
    callerIsOwner,
    owner: OWNER,
    reads: [{ name: 'issues', status: 'waiting' }],
  } satisfies SharedReadsResponse;
  mocks.refreshes = {
    callerIsOwner,
    owner: OWNER,
    refreshes: [
      {
        name: 'feed',
        status: 'waiting',
        declared: { routineId: 'routine-1', gapSeconds: 300 },
      },
    ],
  } satisfies RefreshesResponse;
}

describe('ArtifactAccessTab', () => {
  beforeEach(() => {
    mocks.reads = undefined;
    mocks.refreshes = undefined;
    mocks.team = null;
    mocks.listed = false;
    mocks.databaseId = undefined;
    mocks.setListing.mockClear();
  });

  it('tells the owner what a waiting read and refresh would do', () => {
    waiting(true);
    render(() => <ArtifactAccessTab documentId={DOCUMENT} />);

    expect(screen.getByText('Data this page shares')).toBeTruthy();
    expect(
      screen.getByText(
        'Not shared yet. The page asks to show rows from one of your databases.'
      )
    ).toBeTruthy();
    expect(screen.getByText('Routines this page runs')).toBeTruthy();
    expect(
      screen.getByText(
        'Not running yet. The page asks to run one of your routines, at most every 5 minutes.'
      )
    ).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'Approve' })).toHaveLength(2);
  });

  it('names the owner for everyone else, who has nothing to approve', () => {
    waiting(false);
    render(() => <ArtifactAccessTab documentId={DOCUMENT} />);

    expect(
      screen.getByText(
        'Not shared yet. The page asks Ada to show rows from one of their databases.'
      )
    ).toBeTruthy();
    expect(
      screen.getByText(
        'Not running yet. The page asks to run one of Ada’s routines, at most every 5 minutes.'
      )
    ).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Approve' })).toBeNull();
  });

  it('says which routine an approved refresh runs and when', () => {
    waiting(true);
    mocks.refreshes = {
      callerIsOwner: true,
      owner: OWNER,
      refreshes: [
        {
          name: 'feed',
          status: 'approved',
          routineName: 'Fetch issues',
          approved: { routineId: 'routine-1', gapSeconds: 60 },
          declared: { routineId: 'routine-1', gapSeconds: 60 },
        },
      ],
    } satisfies RefreshesResponse;
    render(() => <ArtifactAccessTab documentId={DOCUMENT} />);

    expect(
      screen.getByText(
        'Runs Fetch issues when the page opens · at most every minute'
      )
    ).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Revoke' })).toBeTruthy();
  });

  it('lets the owner on a team list the artifact in its gallery', () => {
    waiting(true);
    mocks.team = { id: 'team-1' };
    render(() => <ArtifactAccessTab documentId={DOCUMENT} />);

    fireEvent.click(
      screen.getByRole('switch', { name: 'List in your team’s gallery' })
    );

    expect(mocks.setListing).toHaveBeenCalledWith({
      documentId: DOCUMENT,
      listed: true,
    });
  });

  it('offers the gallery to nobody but its owner', () => {
    waiting(false);
    mocks.team = { id: 'team-1' };
    render(() => <ArtifactAccessTab documentId={DOCUMENT} />);
    expect(screen.queryByText('Team gallery')).toBeNull();
  });

  it('tells an owner on no team why there is no gallery to list it in', () => {
    waiting(true);
    mocks.team = null;
    render(() => <ArtifactAccessTab documentId={DOCUMENT} />);

    expect(screen.getByText('Team gallery')).toBeTruthy();
    expect(
      screen.getByText(
        'A team gallery is shared within a team, and you’re not on one. To show this artifact to someone, share it with them.'
      )
    ).toBeTruthy();
    expect(
      screen.queryByRole('switch', { name: 'List in your team’s gallery' })
    ).toBeNull();
  });

  it('opens the database the artifact keeps its data in', () => {
    waiting(false);
    mocks.databaseId = 'db-1';
    const onOpenDatabase = vi.fn();
    render(() => (
      <ArtifactAccessTab
        documentId={DOCUMENT}
        onOpenDatabase={onOpenDatabase}
      />
    ));

    fireEvent.click(screen.getByRole('button', { name: 'Open database' }));

    expect(onOpenDatabase).toHaveBeenCalledWith('db-1');
  });

  it('lets the owner, and only the owner, open a routine the page runs', () => {
    waiting(true);
    const onOpenRoutine = vi.fn();
    const { unmount } = render(() => (
      <ArtifactAccessTab documentId={DOCUMENT} onOpenRoutine={onOpenRoutine} />
    ));

    fireEvent.click(screen.getByRole('button', { name: 'Open routine' }));
    expect(onOpenRoutine).toHaveBeenCalledWith('routine-1');
    unmount();

    waiting(false);
    render(() => (
      <ArtifactAccessTab documentId={DOCUMENT} onOpenRoutine={onOpenRoutine} />
    ));
    expect(screen.queryByRole('button', { name: 'Open routine' })).toBeNull();
  });
});
