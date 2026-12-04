/**
 * `/app/artifacts`: every artifact the person can open, theirs and the ones
 * shared with them, plus their team's gallery when they are on a team, to
 * open and remix. Behind `enable-artifacts`; otherwise Home.
 */

import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useHomeWidgetsAvailable } from '@app/features/home-widgets/views/shared/home-widgets-available';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { TraceFlow, usePending } from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  RedirectSplit,
  usePageViewTracking,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { enableArtifacts } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { idToDisplayName } from '@core/user/util';
import { fireAndForget } from '@core/util/fireAndForget';
import { useUserNames } from '@queries/auth';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { createMemo, createSignal, Show } from 'solid-js';
import {
  type ArtifactItem,
  type ArtifactsPageModel,
  type ArtifactsStatus,
  type ArtifactsTab,
  inTab,
  mergeArtifacts,
  searchArtifacts,
} from './core/gallery';
import {
  useArtifactDocuments,
  useArtifactGallery,
  useRemixArtifact,
} from './queries/gallery';
import { ArtifactGalleryView } from './views/artifact-gallery';
import { MobileArtifactGalleryView } from './views/mobile/artifact-gallery';
import { useAddArtifactToHome } from './views/shared/add-to-home';

const TABS: readonly ArtifactsTab[] = ['all', 'yours', 'shared', 'team'];

function GalleryPage() {
  usePageViewTracking('artifact-gallery');
  const layout = useSplitLayout();
  const userId = useUserId();
  const team = useCurrentTeamQuery();
  const hasTeam = () => team.isSuccess && team.data !== null;
  const documents = useArtifactDocuments();
  const gallery = useArtifactGallery(hasTeam);
  const remix = useRemixArtifact();
  const homeWidgetsAvailable = useHomeWidgetsAvailable();
  const addToHome = useAddArtifactToHome();
  const [search, setSearch] = createSignal('');
  const [chosenTab, setTab] = createSignal<ArtifactsTab>('all');
  // Someone who leaves their team keeps the page, on All.
  const tab = () =>
    chosenTab() === 'team' && !hasTeam() ? 'all' : chosenTab();
  usePending('artifacts.gallery.load', () => documents.isPending());

  const ownerIds = () => [
    ...(documents.documents() ?? []).map((document) => document.ownerId),
    ...(gallery.listings() ?? []).map((listing) => listing.ownerId),
  ];
  // Warms the name cache the display names below read.
  const names = useUserNames({ userIds: ownerIds });
  const items = createMemo<ArtifactItem[]>(() => {
    names();
    const me = userId();
    return mergeArtifacts({
      documents: documents.documents() ?? [],
      gallery: hasTeam() ? (gallery.listings() ?? []) : [],
      userId: me,
      ownerName: (ownerId) =>
        ownerId === me ? t('artifacts.ownerYou') : idToDisplayName(ownerId),
    });
  });
  const tabItems = () => items().filter((item) => inTab(item, tab()));

  const status = (): ArtifactsStatus => {
    if (documents.documents() === undefined) {
      return documents.isError() ? 'error' : 'loading';
    }
    if (tab() === 'team' && gallery.listings() === undefined) {
      return gallery.isError() ? 'error' : 'loading';
    }
    return 'ready';
  };

  const open = (documentId: string, shiftKey = false) => {
    layout.openWithSplit(
      { type: 'artifact', id: documentId },
      { preferNewSplit: shiftKey, activate: true }
    );
  };

  const model: ArtifactsPageModel = {
    status,
    tabs: () =>
      TABS.filter((id) => id !== 'team' || hasTeam()).map((id) => ({
        id,
        count: items().filter((item) => inTab(item, id)).length,
      })),
    tab,
    setTab,
    items: () => searchArtifacts(tabItems(), search()),
    tabTotal: () => tabItems().length,
    total: () => items().length,
    search,
    setSearch,
    retry: () =>
      fireAndForget(
        documents.isError() ? documents.refetch() : gallery.refetch(),
        'artifact-gallery'
      ),
    remixingId: () => (remix.isPending ? remix.variables : undefined),
    open,
    remix: (documentId) => {
      if (remix.isPending) return;
      // The remix is the person's own; on desktop it opens beside the
      // page, and a phone shows one pane.
      remix.mutate(documentId, {
        onSuccess: (created) => open(created.documentId, !isTouchDevice()),
      });
    },
    askAgent: () => openAgentsPage(layout, 'new'),
    get addToHome() {
      if (!homeWidgetsAvailable()) return undefined;
      // A listing someone else owns is remixed first, so their later edits
      // never run on this person's Home as them.
      return (item: ArtifactItem) =>
        addToHome.add(item.documentId, {
          source: 'gallery',
          remixFirst: item.gallery !== undefined && !item.mine,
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
