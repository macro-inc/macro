import { runCreateAction } from '@app/features/command/Launcher';
import { driveKindLabel } from '@app/features/drive-view/components/redesign/kind-label';
import {
  driveItemKind,
  orderDriveDisplayItems,
} from '@app/features/drive-view/core/drive-items';
import { folderAncestors } from '@app/features/drive-view/core/folder-tree';
import { createDriveFolderContentsSource } from '@app/features/drive-view/queries/drive-folder-contents';
import { makeShareAction } from '@app/features/next-soup/actions';
import { openEntityInSplitFromUnifiedList } from '@app/features/next-soup/utils';
import { t } from '@app/lib/i18n';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { type EntityData, EntityRowIcon } from '@entity';
import ShareIcon from '@icon/share.svg';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import FilePlusIcon from '@icon/system/regular/file-plus.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import { useTagSets, useTagSetsReady } from '@property/tags/tag-sets-context';
import { createGraphqlFoldersQuery } from '@queries/storage/graphql-folders';
import { Button } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  on,
  Show,
} from 'solid-js';
import {
  type ProjectsContext,
  useProjectsContext,
} from '../../context/projects-context';
import { canEditProject, type ProjectDetail } from '../../core/project';

/**
 * Dedicated mobile Files section inside the one-page mobile project workspace.
 * Uses 44px+ touch targets with zero platform/touch-class branching (FE-70).
 */
export function MobileProjectFilesSection(props: {
  project: ProjectDetail;
  commands: ReturnType<ProjectsContext['createCommands']>;
}) {
  const projects = useProjectsContext();
  return (
    <Show when={projects.projectFoldersEnabled?.() ?? false}>
      <MobileProjectFilesSectionBody
        project={props.project}
        commands={props.commands}
      />
    </Show>
  );
}

function MobileProjectFilesSectionBody(props: {
  project: ProjectDetail;
  commands: ReturnType<ProjectsContext['createCommands']>;
}) {
  const userId = useUserId();
  const panel = useSplitPanelOrThrow();
  const notificationSource = useGlobalNotificationSource();
  const tagSets = useTagSets();
  const tagSetsReady = useTagSetsReady();
  const foldersQuery = createGraphqlFoldersQuery();
  const shareAction = makeShareAction();

  const [ensuredFolderId, setEnsuredFolderId] = createSignal<string>();
  const [currentFolderId, setCurrentFolderId] = createSignal<string>();

  const rootFolderId = () => props.project.folderId ?? ensuredFolderId();
  const activeFolderId = () => currentFolderId() ?? rootFolderId();

  createEffect(
    on(
      () => [props.project.id, props.project.folderId] as const,
      ([projectId, existingFolderId]) => {
        setCurrentFolderId(undefined);
        if (existingFolderId) {
          setEnsuredFolderId(existingFolderId);
          return;
        }
        if (!props.commands.ensureFolder) return;
        fireAndForget(
          props.commands.ensureFolder(projectId).then((folderId) => {
            if (props.project.id === projectId) setEnsuredFolderId(folderId);
          }),
          'mobile-project-files-ensure'
        );
      }
    )
  );

  const contents = createDriveFolderContentsSource({
    folderId: () => activeFolderId() ?? null,
    sort: () => 'updated_at',
    sortDirection: () => 'desc',
    userId: () => (activeFolderId() ? userId() : undefined),
    tagSets,
    tagSetsReady,
    notificationSource,
  });

  const items = createMemo(() => {
    if (!activeFolderId()) return [];
    return orderDriveDisplayItems(
      contents.items().map((row) => row.entity),
      { foldersFirst: true, sort: 'updated_at', direction: 'desc' }
    );
  });

  const parentSubfolder = createMemo(() => {
    const root = rootFolderId();
    const active = activeFolderId();
    if (!root || !active || root === active) return undefined;
    const chain = folderAncestors(foldersQuery.data ?? [], active);
    const current = chain[chain.length - 1];
    const parent = chain.length > 1 ? chain[chain.length - 2] : undefined;
    return {
      currentName: current?.name ?? '',
      backId: parent && parent.id !== root ? parent.id : undefined,
    };
  });

  const openEntity = (entity: EntityData) => {
    if (entity.type === 'project') {
      setCurrentFolderId(entity.id);
      return;
    }
    fireAndForget(
      openEntityInSplitFromUnifiedList(entity, { splitHandle: panel.handle }),
      'mobile-project-files-open'
    );
  };

  const createDocument = () => {
    const folderId = activeFolderId();
    if (!folderId) return;
    runCreateAction('md', {
      projectId: folderId,
      source: 'drive',
      destination: props.project.name,
      openCreated: () => false,
    });
  };

  return (
    <section
      aria-label={t('tabs.project-files')}
      data-mobile-project-files=""
      class="border-t border-edge-muted/60 pb-4"
    >
      <div class="flex min-h-14 items-center gap-2 px-4">
        <FolderIcon class="size-5 shrink-0 text-ink-muted" aria-hidden="true" />
        <h2 class="text-base font-semibold text-ink">
          {t('tabs.project-files')}
        </h2>
        <span class="text-sm text-ink-muted">
          {t('drive.itemCount', { count: items().length })}
        </span>
        <Show when={canEditProject(props.project) && activeFolderId()}>
          <div class="ml-auto">
            <Button
              variant="secondary"
              size="sm"
              class="min-h-11"
              onClick={createDocument}
            >
              <FilePlusIcon class="size-4" aria-hidden="true" />
              <span>{t('drive.createDocument')}</span>
            </Button>
          </div>
        </Show>
      </div>

      <Show when={parentSubfolder()}>
        {(sub) => (
          <div class="flex min-h-11 items-center gap-2 px-4 pb-1">
            <Button
              variant="ghost"
              size="sm"
              class="min-h-11"
              onClick={() => setCurrentFolderId(sub().backId)}
            >
              <ArrowLeftIcon class="size-4" aria-hidden="true" />
              <span class="truncate">{sub().currentName}</span>
            </Button>
          </div>
        )}
      </Show>

      <Show
        when={!contents.isLoading() || items().length > 0}
        fallback={
          <div class="flex min-h-14 items-center gap-2 px-4 text-sm text-ink-muted">
            <SpinnerIcon class="size-4 animate-spin" aria-hidden="true" />
            <span>{t('drive.loadingFiles')}</span>
          </div>
        }
      >
        <Show
          when={items().length > 0}
          fallback={
            <p class="px-4 py-3 text-sm text-ink-muted">
              {t('drive.projectFilesEmptyTitle')}
            </p>
          }
        >
          <div class="flex flex-col">
            <For each={items()}>
              {(entity) => (
                <div class="flex min-h-14 items-center gap-2 px-4 py-1.5">
                  <button
                    type="button"
                    class="flex min-h-11 min-w-0 flex-1 items-center gap-3 text-left"
                    onClick={() => openEntity(entity)}
                  >
                    <span class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-inset/70">
                      <EntityRowIcon entity={entity} class="size-5" />
                    </span>
                    <div class="flex min-w-0 flex-1 flex-col">
                      <span class="truncate text-sm font-medium text-ink">
                        {entity.name}
                      </span>
                      <span class="truncate text-xs text-ink-muted">
                        {driveKindLabel(driveItemKind(entity))}
                      </span>
                    </div>
                  </button>
                  <Button
                    variant="ghost"
                    size="icon-md"
                    class="min-h-11 min-w-11 shrink-0 text-ink-muted"
                    aria-label={t('drive.share')}
                    onClick={() =>
                      fireAndForget(
                        shareAction.execute([entity]),
                        'mobile-project-files-share'
                      )
                    }
                  >
                    <ShareIcon class="size-4" aria-hidden="true" />
                  </Button>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Show>
    </section>
  );
}
