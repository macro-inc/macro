import {
  getSoupMenuEntities,
  getSoupRowEntities,
} from '@app/features/soup/collection/rows';
import { t } from '@app/lib/i18n';
import { openInNewTab } from '@components/app/tab-layout/open-in-new-tab';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property, PropertyApiValues } from '@property/types';
import { propertyNameInSentence } from '@property/utils/system-labels';
import { type Accessor, batch, createSignal, type JSX, Show } from 'solid-js';
import { DeleteProjectsDialog } from '../components/delete-projects-dialog';
import { ProjectRowMenu } from '../components/project-row-menu';
import { RenameProjectDialog } from '../components/rename-project-dialog';
import type {
  ProjectRow as ProjectRowData,
  ProjectsContext,
} from '../context/projects-context';
import type {
  createProjectCollection,
  ProjectListActivation,
  ProjectListEntity,
} from '../primitives/project-collection';

/** What a project row's menu hands its host. */
export type ProjectRowMenuHost = {
  onOpen(id: string, metadata?: ProjectListActivation): void;
  /** Whether the layout has room to open a project beside the list. */
  canOpenInNewSplit: Accessor<boolean>;
  onCopyLink(id: string): Promise<unknown>;
  onCopyId(id: string): Promise<unknown>;
  onChangeIcon?(project: ProjectRowData['project']): void;
  /** Omit where the host cannot show the project's Share menu. */
  onShare?(id: string): void;
  /** Omit where the host cannot favorite projects. */
  favorite?: {
    isFavorited(project: ProjectRowData['project']): boolean;
    toggle(projects: readonly ProjectRowData['project'][]): void;
  };
};

/**
 * Project row menus with the rename and delete dialogs they open. A menu on
 * a list row acts on the list's selection; one without a row (a timeline
 * bar) acts on its own project.
 */
export function createProjectRowMenus(options: {
  host: ProjectRowMenuHost;
  list: ReturnType<typeof createProjectCollection>['list'];
  commands: ReturnType<ProjectsContext['createCommands']>;
  definition(id: string): Property | undefined;
  /** The menu entry that opened a dialog no longer exists when it closes. */
  focusList(): void;
}) {
  const list = options.list;
  const commands = options.commands;
  const [renaming, setRenaming] = createSignal<ProjectRowData>();
  const [deleting, setDeleting] = createSignal<{
    rows: readonly ProjectRowData[];
    error?: string;
  }>();
  const [deletePending, setDeletePending] = createSignal(false);
  const returnFocusToList = (event: Event) => {
    event.preventDefault();
    options.focusList();
  };
  const setOption = async (
    rows: readonly ProjectRowData[],
    property: Property,
    optionId: string
  ) => {
    const value: PropertyApiValues = {
      valueType: 'SELECT_STRING',
      values: [optionId],
    };
    try {
      await commands.saveProperties(
        rows.map((row) => ({
          id: row.project.id,
          // A row's own value saves exactly like editing its cell.
          property:
            row.properties.find(
              (current) =>
                current.propertyDefinitionId === property.propertyDefinitionId
            ) ?? property,
          value,
        }))
      );
    } catch (error) {
      console.error('Failed to update projects', error);
      const name = propertyNameInSentence(property);
      toast.failure(
        rows.length === 1
          ? t('tasksView.updateProjectPropertyFailed', { property: name })
          : t('tasksView.updateProjectsPropertyFailed', { property: name })
      );
    }
  };
  const deleteProjects = async (rows: readonly ProjectRowData[]) => {
    setDeletePending(true);
    let failedIds: readonly string[];
    try {
      failedIds = await commands.deleteMany(rows.map((row) => row.project.id));
    } catch (error) {
      console.error('Failed to delete projects', error);
      failedIds = rows.map((row) => row.project.id);
    } finally {
      setDeletePending(false);
    }
    const failed = rows.filter((row) => failedIds.includes(row.project.id));
    batch(() => {
      for (const row of rows)
        if (!failed.includes(row)) list.selection.deselectKey(row.project.id);
    });
    if (failed.length === 0) {
      setDeleting(undefined);
      toast.success(t('tasksView.projectsDeleted', { count: rows.length }));
      return;
    }
    // Only the failures remain for a retry.
    setDeleting({
      rows: failed,
      error:
        failed.length === rows.length
          ? t('tasksView.deleteProjectsFailed')
          : t('tasksView.deleteProjectsPartial', {
              deleted: rows.length - failed.length,
              count: rows.length,
            }),
    });
  };

  function Menu(menu: {
    entity: ProjectListEntity;
    rowId?: string;
    children: JSX.Element;
  }) {
    const host = options.host;
    return (
      <ProjectRowMenu
        targets={() =>
          menu.rowId
            ? getSoupMenuEntities(
                menu.entity,
                getSoupRowEntities(list.selection.items())
              )
            : [menu.entity]
        }
        status={options.definition(SYSTEM_PROPERTY_IDS.STATUS)}
        priority={options.definition(SYSTEM_PROPERTY_IDS.PRIORITY)}
        canOpenInNewSplit={host.canOpenInNewSplit()}
        onOpenInNewSplit={(row) =>
          host.onOpen(row.project.id, { newSplit: true })
        }
        onOpenInNewTab={(row) =>
          openInNewTab(() => host.onOpen(row.project.id, { newSplit: false }))
        }
        onRename={(row) => setRenaming(row)}
        onChangeIcon={
          host.onChangeIcon && ((row) => host.onChangeIcon?.(row.project))
        }
        onSetOption={(rows, property, optionId) =>
          fireAndForget(setOption(rows, property, optionId), 'projects')
        }
        onCopyLink={(row) => host.onCopyLink(row.project.id)}
        onCopyId={(row) => host.onCopyId(row.project.id)}
        onShare={host.onShare && ((row) => host.onShare?.(row.project.id))}
        favorite={
          host.favorite && {
            isFavorited: (row) =>
              host.favorite?.isFavorited(row.project) ?? false,
            toggle: (rows) =>
              host.favorite?.toggle(rows.map((row) => row.project)),
          }
        }
        onDelete={(rows) => setDeleting({ rows })}
        onOpenChange={(open) => {
          if (!open || !menu.rowId) return;
          list.focus.set(menu.rowId, { reason: 'pointer', force: true });
          list.selection.setAnchor(menu.rowId);
        }}
        onCloseAutoFocus={(event) => {
          if (renaming() || deleting()) event.preventDefault();
        }}
      >
        {menu.children}
      </ProjectRowMenu>
    );
  }

  function Dialogs() {
    return (
      <>
        <Show when={renaming()} keyed>
          {(row) => (
            <RenameProjectDialog
              name={row.project.name}
              onOpenChange={(open) => {
                if (!open) setRenaming(undefined);
              }}
              onRename={(name) => commands.rename(row.project.id, name)}
              onCloseAutoFocus={returnFocusToList}
            />
          )}
        </Show>
        <Show when={deleting()}>
          {(request) => (
            <DeleteProjectsDialog
              count={request().rows.length}
              pending={deletePending()}
              error={request().error}
              onOpenChange={(open) => {
                if (!open) setDeleting(undefined);
              }}
              onDelete={() =>
                fireAndForget(deleteProjects(request().rows), 'projects')
              }
              onCloseAutoFocus={returnFocusToList}
            />
          )}
        </Show>
      </>
    );
  }

  return { Menu, Dialogs };
}
