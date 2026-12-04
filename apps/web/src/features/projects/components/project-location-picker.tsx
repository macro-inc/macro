import {
  folderAncestors,
  isDescendantFolder,
} from '@app/features/drive-view/core/folder-tree';
import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { EntityIcon } from '@core/component/EntityIcon';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import HardDrivesIcon from '@icon/system/regular/hard-drives.svg';
import { createFolderList, type FolderRow } from '@queries/storage/folder-list';
import {
  ActionDialogShell,
  Button,
  Dialog,
  Dropdown,
  type ManagedDialogProps,
} from '@ui';
import { createMemo, createSignal, For, Show } from 'solid-js';
import {
  type ProjectsContext,
  useProjectsContext,
} from '../context/projects-context';
import { canDeleteProject, type ProjectDetail } from '../core/project';

function formatFolderPath(
  folders: readonly FolderRow[],
  folderId: string
): string {
  const chain = folderAncestors(folders, folderId);
  return chain
    .slice(0, -1)
    .map((entry) => entry.name)
    .join(' / ');
}

function allowedParentFolders(
  folders: readonly FolderRow[],
  projectFolderId: string | null | undefined
): FolderRow[] {
  return folders
    .filter(
      (folder) =>
        !projectFolderId ||
        !isDescendantFolder(folders, projectFolderId, folder.id)
    )
    .sort((a, b) =>
      a.name.localeCompare(b.name, undefined, {
        numeric: true,
        sensitivity: 'base',
      })
    );
}

function ProjectLocationSectionContent(props: {
  project: ProjectDetail;
  commands: ReturnType<ProjectsContext['createCommands']>;
}) {
  const layout = useSplitLayout();
  const folderList = createFolderList();
  const [moving, setMoving] = createSignal(false);

  const ancestors = createMemo(() => {
    const parentId = props.project.parentFolderId;
    if (!parentId) return [];
    return folderAncestors(folderList.folders(), parentId);
  });

  const destinations = createMemo(() =>
    allowedParentFolders(folderList.folders(), props.project.folderId)
  );

  const moveTo = async (parentFolderId: string | null) => {
    if (!props.commands.moveToFolder || moving()) return;
    if ((props.project.parentFolderId ?? null) === parentFolderId) return;
    setMoving(true);
    try {
      await props.commands.moveToFolder(props.project.id, parentFolderId);
      const destinationName = parentFolderId
        ? (folderList.folders().find((f) => f.id === parentFolderId)?.name ??
          t('drive.projectDriveRoot'))
        : t('drive.projectDriveRoot');
      toast.success(
        parentFolderId
          ? t('drive.toastMoved', { count: 1, destination: destinationName })
          : t('drive.toastMovedToRoot', { count: 1 })
      );
    } catch {
      toast.failure(t('entityActions.toastMoveToFolderFailed'));
    } finally {
      setMoving(false);
    }
  };

  const openFolderInDrive = (folderId: string | null) => {
    if (folderId) {
      layout.openWithSplit({ type: 'project', id: folderId });
      return;
    }
    layout.openWithSplit({ type: 'component', id: 'documents-view' });
  };

  return (
    <SidePanel.Section
      id="location"
      title={t('drive.projectLocation')}
      defaultOpen
      order={2}
    >
      <div
        data-project-location-section=""
        class="flex flex-col gap-2.5 px-1 text-sm"
      >
        <nav
          aria-label={t('drive.projectLocation')}
          class="flex flex-wrap items-center gap-1 text-xs text-ink-muted"
        >
          <button
            type="button"
            class="inline-flex items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:bg-hover hover:text-ink"
            onClick={() => openFolderInDrive(null)}
          >
            <HardDrivesIcon class="size-3.5 shrink-0" aria-hidden="true" />
            <span>{t('drive.projectDriveRoot')}</span>
          </button>
          <For each={ancestors()}>
            {(segment) => (
              <>
                <CaretRightIcon
                  class="size-3 shrink-0 text-ink-subtle"
                  aria-hidden="true"
                />
                <button
                  type="button"
                  class="inline-flex max-w-40 items-center gap-1 rounded px-1.5 py-0.5 transition-colors hover:bg-hover hover:text-ink"
                  onClick={() => openFolderInDrive(segment.id)}
                >
                  <Show
                    when={segment.initiativeId}
                    fallback={
                      <FolderIcon
                        class="size-3.5 shrink-0"
                        aria-hidden="true"
                      />
                    }
                  >
                    <EntityIcon
                      targetType="initiative"
                      appearance={segment.appearance}
                      size="xs"
                    />
                  </Show>
                  <span class="truncate">{segment.name}</span>
                </button>
              </>
            )}
          </For>
        </nav>

        <div class="flex flex-wrap items-center gap-2">
          <Show
            when={
              canDeleteProject(props.project) && props.commands.moveToFolder
            }
          >
            <Dropdown placement="bottom-start">
              <Dropdown.Trigger
                as={Button}
                variant="secondary"
                size="xs"
                disabled={moving()}
              >
                <FolderIcon class="size-3.5" aria-hidden="true" />
                <span>{t('drive.move')}</span>
                <CaretDownIcon class="size-3 text-ink-muted" />
              </Dropdown.Trigger>
              <Dropdown.Content class="max-h-64 min-w-56 overflow-y-auto">
                <Dropdown.Item
                  onSelect={() =>
                    fireAndForget(moveTo(null), 'project-location')
                  }
                >
                  <HardDrivesIcon
                    class="size-3.5 shrink-0 text-ink-muted"
                    aria-hidden="true"
                  />
                  <span class="flex-1 truncate">
                    {t('drive.projectDriveRoot')}
                  </span>
                  <Show when={!props.project.parentFolderId}>
                    <CheckIcon class="size-3.5 shrink-0 text-accent" />
                  </Show>
                </Dropdown.Item>
                <Show when={destinations().length > 0}>
                  <Dropdown.Separator />
                </Show>
                <For each={destinations()}>
                  {(folder) => {
                    const path = () =>
                      formatFolderPath(folderList.folders(), folder.id);
                    return (
                      <Dropdown.Item
                        onSelect={() =>
                          fireAndForget(moveTo(folder.id), 'project-location')
                        }
                      >
                        <Show
                          when={folder.initiativeId}
                          fallback={
                            <FolderIcon
                              class="size-3.5 shrink-0 text-ink-muted"
                              aria-hidden="true"
                            />
                          }
                        >
                          <EntityIcon
                            targetType="initiative"
                            appearance={folder.appearance}
                            size="xs"
                          />
                        </Show>
                        <div class="flex min-w-0 flex-1 flex-col">
                          <span class="truncate">{folder.name}</span>
                          <Show when={path()}>
                            {(p) => (
                              <span class="truncate text-[11px] text-ink-subtle">
                                {p()}
                              </span>
                            )}
                          </Show>
                        </div>
                        <Show when={props.project.parentFolderId === folder.id}>
                          <CheckIcon class="size-3.5 shrink-0 text-accent" />
                        </Show>
                      </Dropdown.Item>
                    );
                  }}
                </For>
              </Dropdown.Content>
            </Dropdown>
          </Show>

          <Show when={props.project.folderId}>
            {(folderId) => (
              <Button
                variant="ghost"
                size="xs"
                onClick={() => openFolderInDrive(folderId())}
              >
                {t('drive.openInDrive')}
              </Button>
            )}
          </Show>
        </div>
      </div>
    </SidePanel.Section>
  );
}

/**
 * Details side-panel section showing where a project sits in Drive and letting
 * owners move it into another folder (or back to Drive root) without cycles.
 */
export function ProjectLocationSection(props: {
  project: ProjectDetail;
  commands: ReturnType<ProjectsContext['createCommands']>;
}) {
  const projects = useProjectsContext();
  return (
    <Show when={projects.projectFoldersEnabled?.() ?? false}>
      <ProjectLocationSectionContent
        project={props.project}
        commands={props.commands}
      />
    </Show>
  );
}

function ProjectLocationFieldContent(props: {
  parentFolderId: string | null | undefined;
  disabled?: boolean;
  onChange: (folderId: string | null) => void;
}) {
  const folderList = createFolderList();

  const selectedFolder = createMemo(() => {
    const id = props.parentFolderId;
    if (!id) return undefined;
    return folderList.folders().find((folder) => folder.id === id);
  });

  const destinations = createMemo(() =>
    allowedParentFolders(folderList.folders(), undefined)
  );

  return (
    <Dropdown placement="bottom-start">
      <Dropdown.Trigger
        as={Button}
        type="button"
        variant="secondary"
        size="xs"
        disabled={props.disabled}
        aria-label={t('drive.projectLocation')}
        data-project-location-picker=""
        class="max-w-56 gap-1.5"
      >
        <Show
          when={selectedFolder()}
          fallback={
            <>
              <HardDrivesIcon
                class="size-3.5 shrink-0 text-ink-muted"
                aria-hidden="true"
              />
              <span class="truncate">{t('drive.projectDriveRoot')}</span>
            </>
          }
        >
          {(folder) => (
            <>
              <Show
                when={folder().initiativeId}
                fallback={
                  <FolderIcon
                    class="size-3.5 shrink-0 text-ink-muted"
                    aria-hidden="true"
                  />
                }
              >
                <EntityIcon
                  targetType="initiative"
                  appearance={folder().appearance}
                  size="xs"
                />
              </Show>
              <span class="truncate">{folder().name}</span>
            </>
          )}
        </Show>
        <CaretDownIcon
          class="size-3 shrink-0 text-ink-muted"
          aria-hidden="true"
        />
      </Dropdown.Trigger>
      <Dropdown.Content class="max-h-64 min-w-56 overflow-y-auto">
        <Dropdown.Item onSelect={() => props.onChange(null)}>
          <HardDrivesIcon
            class="size-3.5 shrink-0 text-ink-muted"
            aria-hidden="true"
          />
          <span class="flex-1 truncate">{t('drive.projectDriveRoot')}</span>
          <Show when={!props.parentFolderId}>
            <CheckIcon class="size-3.5 shrink-0 text-accent" />
          </Show>
        </Dropdown.Item>
        <Show when={destinations().length > 0}>
          <Dropdown.Separator />
        </Show>
        <For each={destinations()}>
          {(folder) => {
            const path = () =>
              formatFolderPath(folderList.folders(), folder.id);
            return (
              <Dropdown.Item onSelect={() => props.onChange(folder.id)}>
                <Show
                  when={folder.initiativeId}
                  fallback={
                    <FolderIcon
                      class="size-3.5 shrink-0 text-ink-muted"
                      aria-hidden="true"
                    />
                  }
                >
                  <EntityIcon
                    targetType="initiative"
                    appearance={folder.appearance}
                    size="xs"
                  />
                </Show>
                <div class="flex min-w-0 flex-1 flex-col">
                  <span class="truncate">{folder.name}</span>
                  <Show when={path()}>
                    {(p) => (
                      <span class="truncate text-[11px] text-ink-subtle">
                        {p()}
                      </span>
                    )}
                  </Show>
                </div>
                <Show when={props.parentFolderId === folder.id}>
                  <CheckIcon class="size-3.5 shrink-0 text-accent" />
                </Show>
              </Dropdown.Item>
            );
          }}
        </For>
      </Dropdown.Content>
    </Dropdown>
  );
}

/** Compact parent-folder picker pill for the `CreateProject` composer. */
export function ProjectLocationField(props: {
  parentFolderId: string | null | undefined;
  disabled?: boolean;
  onChange: (folderId: string | null) => void;
}) {
  const projects = useProjectsContext();
  return (
    <Show when={projects.projectFoldersEnabled?.() ?? false}>
      <ProjectLocationFieldContent
        parentFolderId={props.parentFolderId}
        disabled={props.disabled}
        onChange={props.onChange}
      />
    </Show>
  );
}

/** Modal dialog for moving a project from its title menu. */
export function MoveProjectFolderDialog(
  props: ManagedDialogProps & {
    project: ProjectDetail;
    onMove: (parentFolderId: string | null) => Promise<void>;
  }
) {
  const folderList = createFolderList();
  const [query, setQuery] = createSignal('');
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal<string>();

  const destinations = createMemo(() => {
    const allowed = allowedParentFolders(
      folderList.folders(),
      props.project.folderId
    );
    const term = query().trim().toLocaleLowerCase();
    if (!term) return allowed;
    return allowed.filter((folder) =>
      folder.name.toLocaleLowerCase().includes(term)
    );
  });

  const handleSelect = async (parentFolderId: string | null) => {
    if (pending()) return;
    setPending(true);
    setError(undefined);
    try {
      await props.onMove(parentFolderId);
      props.onOpenChange(false);
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : t('entityActions.toastMoveToFolderFailed')
      );
    } finally {
      setPending(false);
    }
  };

  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange} class="w-110">
      <ActionDialogShell>
        <div class="flex flex-col gap-3 p-4">
          <Dialog.Title class="text-base font-semibold text-ink">
            {t('drive.moveProjectToFolder')}
          </Dialog.Title>
          <input
            type="search"
            value={query()}
            onInput={(event) => setQuery(event.currentTarget.value)}
            placeholder={t('entityActions.movePickerSearch')}
            class="h-9 w-full rounded-lg border border-edge bg-surface px-3 text-sm text-ink outline-none focus:border-accent"
          />
          <Show when={error()}>
            {(message) => (
              <p role="alert" class="text-xs text-failure">
                {message()}
              </p>
            )}
          </Show>
          <div class="flex max-h-64 flex-col gap-0.5 overflow-y-auto">
            <button
              type="button"
              disabled={pending()}
              class="flex min-h-9 items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-hover"
              onClick={() => fireAndForget(handleSelect(null), 'project-move')}
            >
              <HardDrivesIcon
                class="size-4 shrink-0 text-ink-muted"
                aria-hidden="true"
              />
              <span class="flex-1 truncate font-medium">
                {t('drive.projectDriveRoot')}
              </span>
              <Show when={!props.project.parentFolderId}>
                <CheckIcon class="size-4 shrink-0 text-accent" />
              </Show>
            </button>
            <For each={destinations()}>
              {(folder) => {
                const path = () =>
                  formatFolderPath(folderList.folders(), folder.id);
                return (
                  <button
                    type="button"
                    disabled={pending()}
                    class="flex min-h-9 items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-hover"
                    onClick={() =>
                      fireAndForget(handleSelect(folder.id), 'project-move')
                    }
                  >
                    <Show
                      when={folder.initiativeId}
                      fallback={
                        <FolderIcon
                          class="size-4 shrink-0 text-ink-muted"
                          aria-hidden="true"
                        />
                      }
                    >
                      <EntityIcon
                        targetType="initiative"
                        appearance={folder.appearance}
                        size="sm"
                      />
                    </Show>
                    <div class="flex min-w-0 flex-1 flex-col">
                      <span class="truncate font-medium">{folder.name}</span>
                      <Show when={path()}>
                        {(p) => (
                          <span class="truncate text-xs text-ink-subtle">
                            {p()}
                          </span>
                        )}
                      </Show>
                    </div>
                    <Show when={props.project.parentFolderId === folder.id}>
                      <CheckIcon class="size-4 shrink-0 text-accent" />
                    </Show>
                  </button>
                );
              }}
            </For>
          </div>
          <div class="flex justify-end">
            <Button
              variant="ghost"
              size="sm"
              disabled={pending()}
              onClick={() => props.onOpenChange(false)}
            >
              {t('common.cancel')}
            </Button>
          </div>
        </div>
      </ActionDialogShell>
    </Dialog>
  );
}
