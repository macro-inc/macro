import { t } from '@app/lib/i18n';
import EmptyStateFolderGraphic from '@design/empty-state-folder.svg';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import FilePlusIcon from '@icon/system/regular/file-plus.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import FunnelIcon from '@icon/system/regular/funnel-simple.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Button, EmptyStatePanel } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { For, Match, Show, Switch } from 'solid-js';
import type { DriveViewMode } from '../../core/drive-view-mode';

const ROW_WIDTHS = [
  '3/5',
  '1/2',
  '3/4',
  '1/2',
  '2/3',
  '2/5',
  '3/5',
  '2/3',
] as const;

/** Drive rows or cards while the list loads, at their loaded size. */
export function DriveContentSkeleton(props: {
  mode: DriveViewMode;
  label?: string;
  class?: string;
}) {
  return (
    <Skeleton.Root
      label={props.label ?? t('drive.loadingFiles')}
      class={cn('flex size-full min-h-0 flex-col p-4', props.class)}
    >
      <Show
        when={props.mode === 'grid'}
        fallback={
          <div class="flex flex-col gap-1">
            <For each={ROW_WIDTHS}>
              {(width) => (
                <div class="flex h-11 items-center gap-3 rounded-lg px-3">
                  <Skeleton.Box radius="sm" class="size-5" />
                  <Skeleton.Line width={width} class="max-w-[260px]" />
                  <Skeleton.Line
                    size="xs"
                    width={64}
                    class="ml-auto hidden sm:flex"
                  />
                  <Skeleton.Line size="xs" width={80} class="hidden md:flex" />
                </div>
              )}
            </For>
          </div>
        }
      >
        <div class="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-3">
          <For each={ROW_WIDTHS}>
            {() => (
              <div class="flex flex-col overflow-hidden rounded-xl border border-edge-muted bg-panel">
                <Skeleton.Box radius="sm" class="h-28 w-full rounded-none" />
                <div class="flex flex-col p-3">
                  <Skeleton.Line width="3/4" />
                  <Skeleton.Line size="xs" width="1/2" />
                </div>
              </div>
            )}
          </For>
        </div>
      </Show>
    </Skeleton.Root>
  );
}

/** Trailing rows while the next page of a list loads. */
export function DriveLoadingMoreRows(props: {
  count?: number;
  /** Folder children: shorter rows, indented under their folder. */
  indent?: number;
  class?: string;
}) {
  return (
    <Skeleton.Root
      label={t('drive.loadingMore')}
      class={cn('flex flex-col', props.class)}
    >
      <For each={ROW_WIDTHS.slice(0, props.count ?? 2)}>
        {(width) => (
          <div
            class="flex items-center gap-3 px-3"
            classList={{
              'h-11': props.indent === undefined,
              'h-9': props.indent !== undefined,
            }}
            style={
              props.indent === undefined
                ? undefined
                : { 'padding-left': `${props.indent}px` }
            }
          >
            <Skeleton.Box radius="sm" class="size-4" />
            <Skeleton.Line width={width} class="max-w-[260px]" />
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

export type DriveEmptyReason =
  | 'my-drive'
  | 'folder'
  | 'shared'
  | 'recent'
  | 'starred'
  | 'trash'
  | 'search'
  | 'filters'
  | 'error';

export function DriveRedesignEmptyState(props: {
  reason: DriveEmptyReason;
  isInFolder?: boolean;
  onCreateDocument?: () => void;
  onCreateFolder?: () => void;
  onClearFilters?: () => void;
  onClearSearch?: () => void;
  onSearchAllDrive?: () => void;
  onBackToDrive?: () => void;
  onRetry?: () => void;
}) {
  return (
    <Switch>
      <Match when={props.reason === 'error'}>
        <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 p-6 text-center text-sm text-ink-muted">
          <span>{t('drive.loadFailed')}</span>
          <Button variant="secondary" size="sm" onClick={props.onRetry}>
            {t('drive.tryAgain')}
          </Button>
        </div>
      </Match>
      <Match when={props.reason === 'search'}>
        <EmptyStatePanel
          centered
          graphic={SearchIcon}
          graphicClass="size-10 text-ink-muted"
          title={t('drive.emptySearchTitle')}
          description={t('drive.emptySearchDescription')}
          primaryAction={
            props.isInFolder && props.onSearchAllDrive
              ? {
                  label: t('drive.searchAllDrive'),
                  icon: SearchIcon,
                  onClick: props.onSearchAllDrive,
                }
              : props.onClearSearch
                ? {
                    label: t('drive.clearSearch'),
                    onClick: props.onClearSearch,
                  }
                : undefined
          }
          secondaryAction={
            props.isInFolder && props.onClearSearch
              ? {
                  label: t('drive.clearSearch'),
                  onClick: props.onClearSearch,
                }
              : undefined
          }
        />
      </Match>
      <Match when={props.reason === 'filters'}>
        <EmptyStatePanel
          centered
          graphic={FunnelIcon}
          graphicClass="size-10 text-ink-muted"
          title={t('drive.emptyFilterTitle')}
          description={t('drive.emptyFilterDescription')}
          primaryAction={
            props.onClearFilters
              ? {
                  label: t('drive.clearAllFilters'),
                  onClick: props.onClearFilters,
                }
              : undefined
          }
        />
      </Match>
      <Match when={props.reason === 'folder'}>
        <EmptyStatePanel
          centered
          graphic={EmptyStateFolderGraphic}
          title={t('drive.emptyFolderTitle')}
          description={t('drive.emptyFolderDescription')}
          primaryAction={
            props.onCreateDocument
              ? {
                  label: t('drive.createDocument'),
                  icon: FilePlusIcon,
                  onClick: props.onCreateDocument,
                }
              : undefined
          }
          secondaryAction={
            props.onCreateFolder
              ? {
                  label: t('drive.newSubfolder'),
                  icon: FolderPlusIcon,
                  onClick: props.onCreateFolder,
                }
              : props.onBackToDrive
                ? {
                    label: t('drive.backToDrive'),
                    icon: ArrowLeftIcon,
                    onClick: props.onBackToDrive,
                  }
                : undefined
          }
        />
      </Match>
      <Match when={props.reason === 'shared'}>
        <EmptyStatePanel
          centered
          graphic={UsersIcon}
          graphicClass="size-10 text-ink-muted"
          title={t('drive.emptySharedTitle')}
          description={t('drive.emptySharedDescription')}
        />
      </Match>
      <Match when={props.reason === 'recent'}>
        <EmptyStatePanel
          centered
          title={t('drive.emptyRecentTitle')}
          description={t('drive.emptyRecentDescription')}
          primaryAction={
            props.onCreateDocument
              ? {
                  label: t('drive.createDocument'),
                  icon: FilePlusIcon,
                  onClick: props.onCreateDocument,
                }
              : undefined
          }
        />
      </Match>
      <Match when={props.reason === 'starred'}>
        <EmptyStatePanel
          centered
          graphic={StarIcon}
          graphicClass="size-10 text-ink-muted"
          title={t('drive.emptyStarredTitle')}
          description={t('drive.emptyStarredDescription')}
          primaryAction={
            props.onBackToDrive
              ? {
                  label: t('drive.backToDrive'),
                  icon: ArrowLeftIcon,
                  onClick: props.onBackToDrive,
                }
              : undefined
          }
        />
      </Match>
      <Match when={props.reason === 'trash'}>
        <EmptyStatePanel
          centered
          graphic={TrashIcon}
          graphicClass="size-10 text-ink-muted"
          title={t('drive.emptyTrashTitle')}
          description={t('drive.emptyTrashDescription')}
        />
      </Match>
      <Match when={true}>
        <EmptyStatePanel
          centered
          graphic={EmptyStateFolderGraphic}
          title={t('drive.emptyMyDriveTitle')}
          description={t('drive.emptyMyDriveDescription')}
          primaryAction={
            props.onCreateDocument
              ? {
                  label: t('drive.createDocument'),
                  icon: FilePlusIcon,
                  onClick: props.onCreateDocument,
                }
              : undefined
          }
          secondaryAction={
            props.onCreateFolder
              ? {
                  label: t('drive.newFolderInline'),
                  icon: FolderPlusIcon,
                  onClick: props.onCreateFolder,
                }
              : undefined
          }
        />
      </Match>
    </Switch>
  );
}
