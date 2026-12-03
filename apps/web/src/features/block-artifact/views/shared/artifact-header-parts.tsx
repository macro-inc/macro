import {
  useHomeWidgets,
  useRemoveHomeWidget,
} from '@app/features/home-widgets/queries/home-widgets';
import { useHomeWidgetsAvailable } from '@app/features/home-widgets/views/shared/home-widgets-available';
import { formatLocale, t } from '@app/lib/i18n';
import type { BlockTool } from '@components/app/block-tool';
import type { FileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useBlockId } from '@core/block';
import { getShareDrawerRecipientInput } from '@core/component/TopBar/ShareButton';
import IconShared from '@icon/share.svg';
import ClockCounterClockwise from '@icon/system/regular/clock-counter-clockwise.svg';
import GitFork from '@icon/system/regular/git-fork.svg';
import House from '@icon/system/regular/house.svg';
import PushPin from '@icon/system/regular/push-pin.svg';
import PushPinSlash from '@icon/system/regular/push-pin-slash.svg';
import Stack from '@icon/system/regular/stack.svg';
import type { ArtifactScene } from '@service-storage/generated/schemas/artifactScene';
import type { ArtifactVersionSummaryResponse } from '@service-storage/generated/schemas/artifactVersionSummaryResponse';
import { createMemo } from 'solid-js';
import type { ArtifactSelection } from '../../primitives/create-artifact-selection';
import { useArtifactShare } from '../../primitives/use-artifact-share';
import { useArtifact, useArtifactVersions } from '../../queries/artifact';
import { useRemixArtifact } from '../../queries/gallery';
import { useArtifactPins, useToggleArtifactPin } from '../../queries/pins';
import { useAddArtifactToHome } from './add-to-home';

export type ArtifactHeaderProps = { selection: ArtifactSelection };

/** One row of the version picker. */
export type VersionOption = { number: number; label: string };

/** One row of the scene picker; `id` is `undefined` for `index.html`. */
export type SceneOption = { id: string | undefined; label: string };

function versionLabel(
  version: ArtifactVersionSummaryResponse,
  current: number | undefined
): string {
  if (version.number === current) {
    return t('artifacts.currentVersion', { number: version.number });
  }
  const date = new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(version.createdAt));
  return t('artifacts.versionPublished', { number: version.number, date });
}

/**
 * The artifact block's title menu operations, its Share action, and the
 * version and scene choices the desktop header shows as pickers and the
 * touch title menu as rows.
 */
export function useArtifactHeaderTools(props: ArtifactHeaderProps) {
  const blockId = useBlockId();
  const artifact = useArtifact(() => blockId);
  const versions = useArtifactVersions(() => blockId);
  const pins = useArtifactPins(() => true);
  const togglePin = useToggleArtifactPin();
  const remix = useRemixArtifact();
  const layout = useSplitLayout();
  const pinned = () =>
    pins.isSuccess && pins.data.some((pin) => pin.documentId === blockId);
  const homeWidgetsAvailable = useHomeWidgetsAvailable();
  const homeWidgets = useHomeWidgets(homeWidgetsAvailable);
  const addToHome = useAddArtifactToHome();
  const removeFromHome = useRemoveHomeWidget();
  const onHome = () =>
    homeWidgets.isSuccess &&
    homeWidgets.data.some((widget) => widget.itemId === blockId);

  const openShare = useArtifactShare(blockId);

  const current = () =>
    artifact.isSuccess ? artifact.data.current.number : undefined;

  const versionOptions = createMemo<VersionOption[]>(() =>
    versions.isSuccess
      ? versions.data.map((version) => ({
          number: version.number,
          label: versionLabel(version, current()),
        }))
      : []
  );

  // Scenes are known for the current version; an older one opens at its
  // index page.
  const sceneOptions = createMemo<SceneOption[]>(() => {
    if (props.selection.version() !== undefined || !artifact.isSuccess) {
      return [];
    }
    const scenes: ArtifactScene[] = artifact.data.current.scenes;
    if (scenes.length === 0) return [];
    return [
      { id: undefined, label: t('artifacts.mainScene') },
      ...scenes.map((scene) => ({ id: scene.id, label: scene.title })),
    ];
  });

  const shownVersion = () => props.selection.version() ?? current();

  const ops = (): FileOperation[] => {
    const rows: FileOperation[] = [];
    if (versionOptions().length > 1) {
      rows.push({
        group: 'file',
        get label() {
          return t('artifacts.versions');
        },
        icon: ClockCounterClockwise,
        children: versionOptions().map((option) => ({
          id: `version-${option.number}`,
          label: option.label,
          action: () =>
            props.selection.showVersion(
              option.number === current() ? undefined : option.number
            ),
        })),
      });
    }
    if (sceneOptions().length > 0) {
      rows.push({
        group: 'file',
        get label() {
          return t('artifacts.scene');
        },
        icon: Stack,
        children: sceneOptions().map((option) => ({
          id: `scene-${option.id ?? 'main'}`,
          label: option.label,
          action: () => props.selection.showScene(option.id),
        })),
      });
    }
    // Anyone who can open an artifact can keep it on their rail.
    rows.push({
      group: 'file',
      get label() {
        return pinned()
          ? t('artifacts.unpinFromRail')
          : t('artifacts.pinToRail');
      },
      get icon() {
        return pinned() ? PushPinSlash : PushPin;
      },
      action: () => togglePin.mutate({ documentId: blockId, pinned: pinned() }),
    });
    // Anyone who can open it can show it live on their own Home, with the
    // scene the block shows.
    if (homeWidgetsAvailable()) {
      rows.push({
        group: 'file',
        get label() {
          return onHome() ? t('homeWidgets.remove') : t('homeWidgets.add');
        },
        icon: House,
        action: () => {
          if (onHome()) {
            removeFromHome.mutate(blockId);
            return;
          }
          if (addToHome.pending()) return;
          addToHome.add(blockId, {
            source: 'menu',
            scene: props.selection.scene(),
          });
        },
      });
    }
    // Anyone who can open it can remix it into their own: a copy of its
    // page with an empty copy of its database, opened in its place.
    rows.push({
      group: 'file',
      get label() {
        return remix.isPending
          ? t('artifacts.galleryRemixing')
          : t('artifacts.remix');
      },
      icon: GitFork,
      action: () => {
        if (remix.isPending) return;
        remix.mutate(blockId, {
          onSuccess: (created) =>
            layout.openWithSplit(
              { type: 'artifact', id: created.documentId },
              { activate: true }
            ),
        });
      },
    });
    // An artifact's content is its versions, so it has no copy or download.
    // Its own database outlives it; only access through the page ends.
    const hasDatabase = artifact.isSuccess && artifact.data.databaseId !== null;
    rows.push(
      { op: 'rename' },
      { op: 'moveToProject' },
      {
        op: 'delete',
        note: hasDatabase ? t('artifacts.deleteKeepsDatabase') : undefined,
      }
    );
    return rows;
  };

  const share: BlockTool = {
    group: 'sharing',
    label: () => t('entityActions.share'),
    icon: IconShared,
    action: openShare,
    focusTarget: getShareDrawerRecipientInput,
  };

  return {
    ops,
    openShare,
    versionOptions,
    sceneOptions,
    shownVersion,
    actions: { share },
  };
}
