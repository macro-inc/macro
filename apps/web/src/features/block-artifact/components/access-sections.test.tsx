import type { RefreshesResponse } from '@service-storage/generated/schemas/refreshesResponse';
import type { SharedReadsResponse } from '@service-storage/generated/schemas/sharedReadsResponse';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
  ArtifactConsentRow,
  ArtifactDataList,
  ArtifactRoutineList,
} from './access-sections';

const mocks = vi.hoisted(() => ({
  reads: undefined as SharedReadsResponse | undefined,
  refreshes: undefined as RefreshesResponse | undefined,
  withdraw: vi.fn(async () => undefined),
  /** The artifact's own database, when it keeps one. */
  databaseId: undefined as string | undefined,
}));

const settled = (data: () => unknown) => ({
  get isPending() {
    return data() === undefined;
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
  waitingCount: () => 0,
}));
vi.mock('../queries/refresh', () => ({
  useRefreshes: () => settled(() => mocks.refreshes),
  useRefreshActions: () => ({
    revoke: { isPending: false, mutateAsync: async () => undefined },
  }),
  waitingRefreshCount: () => 0,
}));
vi.mock('../queries/artifact', () => ({
  useArtifact: () => ({
    get isPending() {
      return mocks.databaseId === undefined;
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
    known: () => true,
    granted: () => true,
    allow: async () => undefined,
    withdraw: mocks.withdraw,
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

function Lists(props: {
  onOpenDatabase?: (databaseId: string) => void;
  onOpenRoutine?: (routineId: string) => void;
}) {
  return (
    <>
      <ArtifactDataList
        documentId={DOCUMENT}
        onOpenDatabase={props.onOpenDatabase}
      />
      <ArtifactRoutineList
        documentId={DOCUMENT}
        onOpenRoutine={props.onOpenRoutine}
      />
    </>
  );
}

describe('artifact access sections', () => {
  beforeEach(() => {
    mocks.reads = undefined;
    mocks.refreshes = undefined;
    mocks.databaseId = undefined;
    mocks.withdraw.mockClear();
  });

  it('tells the owner what a waiting read and refresh would do', () => {
    waiting(true);
    render(() => <Lists />);

    expect(
      screen.getByText(
        'Not shared yet. The page asks to show rows from one of your databases.'
      )
    ).toBeTruthy();
    expect(
      screen.getByText(
        'Not running yet. The page asks to run one of your routines, at most every 5 minutes.'
      )
    ).toBeTruthy();
    expect(screen.getAllByRole('button', { name: 'Approve' })).toHaveLength(2);
  });

  it('names the owner for everyone else, who has nothing to approve', () => {
    waiting(false);
    render(() => <Lists />);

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
    render(() => <Lists />);

    expect(
      screen.getByText('Runs Fetch issues on open · at most every minute')
    ).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Revoke' })).toBeTruthy();
  });

  it('opens the database the artifact keeps its data in', () => {
    waiting(false);
    mocks.databaseId = 'db-1';
    const onOpenDatabase = vi.fn();
    render(() => <Lists onOpenDatabase={onOpenDatabase} />);

    fireEvent.click(screen.getByRole('button', { name: 'Open database' }));

    expect(onOpenDatabase).toHaveBeenCalledWith('db-1');
  });

  it('lets the owner, and only the owner, open a routine the page runs', () => {
    waiting(true);
    const onOpenRoutine = vi.fn();
    const { unmount } = render(() => <Lists onOpenRoutine={onOpenRoutine} />);

    fireEvent.click(screen.getByRole('button', { name: 'Open routine' }));
    expect(onOpenRoutine).toHaveBeenCalledWith('routine-1');
    unmount();

    waiting(false);
    render(() => <Lists onOpenRoutine={onOpenRoutine} />);
    expect(screen.queryByRole('button', { name: 'Open routine' })).toBeNull();
  });

  it('lets a viewer stop the page acting as them', () => {
    render(() => <ArtifactConsentRow documentId={DOCUMENT} />);

    expect(screen.getByText('Acts as you')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Turn off' }));

    expect(mocks.withdraw).toHaveBeenCalledOnce();
  });
});
