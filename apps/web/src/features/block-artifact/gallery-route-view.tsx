/**
 * `/app/artifacts`: the team gallery, the artifacts teammates listed for the
 * team to open and remix. Behind `enable-artifacts`; otherwise Home.
 */

import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { TraceFlow, usePending } from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  RedirectSplit,
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { enableArtifacts } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { idToDisplayName } from '@core/user/util';
import { fireAndForget } from '@core/util/fireAndForget';
import { useUserNames } from '@queries/auth';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { createMemo, createSignal, Show } from 'solid-js';
import {
  type ArtifactGalleryModel,
  type GalleryItem,
  type GalleryStatus,
  searchGallery,
} from './core/gallery';
import { useArtifactGallery, useRemixArtifact } from './queries/gallery';
import { ArtifactGalleryView } from './views/artifact-gallery';
import { MobileArtifactGalleryView } from './views/mobile/artifact-gallery';

function GalleryPage() {
  usePageViewTracking('artifact-gallery');
  const layout = useSplitLayout();
  const team = useCurrentTeamQuery();
  const hasTeam = () => team.isSuccess && team.data !== null;
  const gallery = useArtifactGallery(hasTeam);
  const remix = useRemixArtifact();
  const [search, setSearch] = createSignal('');
  usePending(
    'artifacts.gallery.load',
    () => team.isPending || (hasTeam() && gallery.isPending)
  );

  const entries = () => (gallery.isSuccess ? gallery.data : []);
  // Warms the name cache the display names below read.
  const names = useUserNames({
    userIds: () => entries().map((entry) => entry.ownerId),
  });
  const items = createMemo<GalleryItem[]>(() => {
    names();
    return entries().map((entry) => ({
      documentId: entry.documentId,
      name: entry.name,
      ownerName: idToDisplayName(entry.ownerId),
      currentVersion: entry.currentVersion,
      updatedAt: entry.updatedAt,
      remixCount: entry.remixCount,
    }));
  });

  const status = (): GalleryStatus => {
    if (team.isPending) return 'loading';
    if (team.isError) return 'error';
    if (!hasTeam()) return 'no-team';
    if (gallery.isPending) return 'loading';
    if (gallery.isError && !gallery.isSuccess) return 'error';
    return 'ready';
  };

  const open = (documentId: string, shiftKey = false) => {
    layout.openWithSplit(
      { type: 'artifact', id: documentId },
      { preferNewSplit: shiftKey, activate: true }
    );
  };

  const model: ArtifactGalleryModel = {
    status,
    items: () => searchGallery(items(), search()),
    total: () => items().length,
    search,
    setSearch,
    retry: () =>
      fireAndForget(
        team.isError ? team.refetch() : gallery.refetch(),
        'artifact-gallery'
      ),
    remixingId: () => (remix.isPending ? remix.variables : undefined),
    open,
    remix: (documentId) => {
      if (remix.isPending) return;
      // The remix is the person's own; on desktop it opens beside the
      // gallery, and a phone shows one pane.
      remix.mutate(documentId, {
        onSuccess: (created) => open(created.documentId, !isTouchDevice()),
      });
    },
  };

  return (
    <Show
      when={isTouchDevice()}
      fallback={<ArtifactGalleryView model={model} />}
    >
      <MobileArtifactGalleryView model={model} />
    </Show>
  );
}

export const ArtifactGalleryRouteView = withAuth(() => {
  const flag = useFeatureFlag(enableArtifacts);

  return (
    <Show
      when={flag().enabled}
      fallback={
        // A flag still loading is not off; a deep link waits for it.
        <Show when={!flag().loading}>
          <RedirectSplit to={{ type: 'component', id: 'home' }} />
        </Show>
      }
    >
      <TraceFlow name="artifacts.gallery">
        <GalleryPage />
      </TraceFlow>
    </Show>
  );
});
