import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useArtifactLinkSharing } from './artifact-link-sharing';

const mocks = vi.hoisted(() => ({
  confirm: vi.fn<() => Promise<boolean>>(),
  copied: [] as string[],
  publicLinksEnabled: true as boolean | undefined,
}));

vi.mock('@ui', () => ({
  Button: () => null,
  confirmDialog: mocks.confirm,
}));
vi.mock('@core/util/useCopyLink', () => ({
  useCopyLink: () => async (link: string) => {
    mocks.copied.push(link);
    return true;
  },
}));
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.example.com',
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({ isSuccess: true, data: { id: 'team-1' } }),
}));
vi.mock('@queries/client', () => ({
  queryClient: { fetchQuery: async () => ({ reads: [] }) },
}));
vi.mock('../queries/shared-reads', () => ({
  sharedReadsQueryOptions: (documentId: string) => ({
    queryKey: ['shared', documentId],
  }),
  readsHeldOnPublicLink: () => [],
  keepSharedReadsCurrent: async () => 0,
}));
vi.mock('../queries/public', () => ({
  useArtifactTeamSettings: () => ({
    isError: false,
    get data() {
      return mocks.publicLinksEnabled === undefined
        ? undefined
        : { publicLinksEnabled: mocks.publicLinksEnabled };
    },
  }),
}));

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';

function sharing(options: { active: boolean; scope: 'NONE' | 'PUBLIC' }) {
  const setLinkShareScope = vi.fn();
  const copyLink = vi.fn();
  const controls = createRoot(() =>
    useArtifactLinkSharing({
      active: () => options.active,
      documentId: () => DOCUMENT,
      scope: () => options.scope,
      setLinkShareScope,
      copyLink,
    })
  );
  return { controls, setLinkShareScope, copyLink };
}

describe('useArtifactLinkSharing', () => {
  beforeEach(() => {
    mocks.confirm.mockReset();
    mocks.copied.length = 0;
    mocks.publicLinksEnabled = true;
  });

  it('sets a public link only after the owner confirms', async () => {
    mocks.confirm.mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    const { controls, setLinkShareScope } = sharing({
      active: true,
      scope: 'NONE',
    });

    controls.setLinkShareScope('PUBLIC');
    await vi.waitFor(() => expect(mocks.confirm).toHaveBeenCalledTimes(1));
    expect(setLinkShareScope).not.toHaveBeenCalled();

    controls.setLinkShareScope('PUBLIC');
    await vi.waitFor(() =>
      expect(setLinkShareScope).toHaveBeenCalledWith('PUBLIC')
    );

    controls.setLinkShareScope('TEAM');
    expect(setLinkShareScope).toHaveBeenLastCalledWith('TEAM');
    expect(mocks.confirm).toHaveBeenCalledTimes(2);
  });

  it('copies the public page while the link is public', async () => {
    const { controls, copyLink } = sharing({ active: true, scope: 'PUBLIC' });

    controls.copyLink();

    await vi.waitFor(() =>
      expect(mocks.copied).toEqual([
        `https://macro.example.com/app/artifact/${DOCUMENT}/public`,
      ])
    );
    expect(copyLink).not.toHaveBeenCalled();
  });

  it('holds the public option until the team allows public links', () => {
    mocks.publicLinksEnabled = undefined;
    const loading = sharing({ active: true, scope: 'NONE' }).controls;
    expect(loading.publicLinkDisabled()).toBe(true);
    expect(loading.publicLinkNote()).toBeUndefined();

    mocks.publicLinksEnabled = false;
    expect(loading.publicLinkNote()).toBeDefined();

    mocks.publicLinksEnabled = true;
    expect(loading.publicLinkDisabled()).toBe(false);
  });

  it('passes everything through for other items', () => {
    mocks.publicLinksEnabled = false;
    const { controls, setLinkShareScope, copyLink } = sharing({
      active: false,
      scope: 'PUBLIC',
    });

    controls.setLinkShareScope('PUBLIC');
    controls.copyLink();

    expect(setLinkShareScope).toHaveBeenCalledWith('PUBLIC');
    expect(copyLink).toHaveBeenCalled();
    expect(controls.publicLinkDisabled()).toBe(false);
    expect(mocks.confirm).not.toHaveBeenCalled();
  });
});
