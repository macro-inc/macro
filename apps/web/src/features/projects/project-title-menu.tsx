import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import type { BlockTool } from '@components/app/block-tool';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { enableProjectFolders } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import PriorityIcon from '@icon/system/regular/chart-bar.svg';
import StatusIcon from '@icon/system/regular/circle-dashed.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import LayoutIcon from '@icon/system/regular/layout.svg';
import RenameIcon from '@icon/system/regular/note-pencil.svg';
import ShareIcon from '@icon/system/regular/share-network.svg';
import SquaresFourIcon from '@icon/system/regular/squares-four.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { formatOptionValue } from '@property/utils/formatting';
import { type ManagedDialogProps, openDialog } from '@ui';
import { createSignal, getOwner, onCleanup, Show } from 'solid-js';
import { ProjectTemplateEditorDialog } from '../project-templates/views/project-template-controls';
import { DeleteProjectsDialog } from './components/delete-projects-dialog';
import { MoveProjectFolderDialog } from './components/project-location-picker';
import { RenameProjectDialog } from './components/rename-project-dialog';
import {
  type ProjectSource,
  type ProjectsContext,
  useProjectsContext,
} from './context/projects-context';
import {
  canDeleteProject,
  canEditProject,
  type ProjectDetail,
  type ProjectSection,
} from './core/project';
import { openProject } from './open-project';
import { MobileProjectTitleMenu } from './views/mobile/project-title-menu';
import { ProjectTitleMenuView } from './views/project-title-menu';

type ProjectTitleMenuProps = {
  project: ProjectDetail;
  source: ProjectSource;
  commands: ReturnType<ProjectsContext['createCommands']>;
  section: ProjectSection;
  onShare(): void;
  onDelete(): void;
};

export type ProjectTitleMenuActions = Record<
  | 'openInNewSplit'
  | 'rename'
  | 'moveToFolder'
  | 'saveTemplate'
  | 'status'
  | 'priority'
  | 'share'
  | 'remove',
  BlockTool
>;

export type ProjectTitleMenuViewProps = {
  project: ProjectDetail;
  actions: ProjectTitleMenuActions;
};

export function ProjectTitleMenu(props: ProjectTitleMenuProps) {
  const context = useProjectsContext();
  const definitions = context.createPropertyDefinitionsSource();
  const projectFoldersFlag = useFeatureFlag(enableProjectFolders);
  const [capturingTemplate, setCapturingTemplate] = createSignal(false);
  const layout = useSplitLayout();
  const owner = getOwner();
  let alive = true;
  onCleanup(() => {
    alive = false;
  });
  const definition = (id: string) =>
    definitions
      .properties()
      .find((property) => property.propertyDefinitionId === id);
  const ownValue = (property: Property) =>
    props.source
      .properties()
      .find(
        (current) =>
          current.propertyDefinitionId === property.propertyDefinitionId
      ) ?? property;
  const setOption = async (property: Property, optionId: string) => {
    if (!canEditProject(props.project)) return;
    try {
      await props.commands.saveProperty(props.project.id, ownValue(property), {
        valueType: 'SELECT_STRING',
        values: [optionId],
      });
    } catch (error) {
      console.error('Failed to update project', error);
      toast.failure(`Could not update ${property.displayName.toLowerCase()}`);
    }
  };
  const renameProject = async (name: string) => {
    if (!canEditProject(props.project))
      throw new Error('Project is read-only.');
    await props.commands.rename(props.project.id, name);
  };
  const RenameDialog = (dialog: ManagedDialogProps) => (
    <RenameProjectDialog
      name={props.project.name}
      onOpenChange={dialog.onOpenChange}
      onRename={renameProject}
    />
  );
  const MoveFolderDialog = (dialog: ManagedDialogProps) => (
    <MoveProjectFolderDialog
      open={dialog.open}
      onOpenChange={dialog.onOpenChange}
      project={props.project}
      onMove={async (parentFolderId) => {
        if (!props.commands.moveToFolder) return;
        await props.commands.moveToFolder(props.project.id, parentFolderId);
        toast.success(
          parentFolderId
            ? t('drive.toastMoved', {
                count: 1,
                destination: t('drive.folders'),
              })
            : t('drive.toastMovedToRoot', { count: 1 })
        );
      }}
    />
  );
  const DeleteDialog = (dialog: ManagedDialogProps) => {
    const [error, setError] = createSignal<string>();
    const deleteProject = async () => {
      if (!canDeleteProject(props.project)) {
        setError('Only the project owner can delete it.');
        return;
      }
      const projectId = props.project.id;
      setError(undefined);
      try {
        await props.commands.delete(projectId);
        if (props.project.id === projectId) props.onDelete();
        dialog.onOpenChange(false);
      } catch (error) {
        if (props.project.id !== projectId) return;
        setError(
          error instanceof Error ? error.message : 'Could not delete project.'
        );
      }
    };
    return (
      <DeleteProjectsDialog
        count={1}
        pending={props.commands.pending()}
        error={error()}
        onOpenChange={dialog.onOpenChange}
        onDelete={() => fireAndForget(deleteProject(), 'projects')}
      />
    );
  };
  const optionTool = (propertyId: string, label: string): BlockTool => ({
    label,
    group: 'file',
    action: () => {},
    icon: propertyId === SYSTEM_PROPERTY_IDS.STATUS ? StatusIcon : PriorityIcon,
    condition: () =>
      canEditProject(props.project) && Boolean(definition(propertyId)),
    get children() {
      const property = definition(propertyId);
      return (property?.options ?? []).map((option) => ({
        label: formatOptionValue(option),
        action: () => {
          if (property)
            fireAndForget(setOption(property, option.id), 'projects');
        },
      }));
    },
  });
  const saveAsTemplate = async () => {
    const templates = context.templates;
    if (!templates?.enabled() || capturingTemplate() || definitions.loading())
      return;
    const viewer = templates.userId();
    const id = props.project.id;
    setCapturingTemplate(true);
    try {
      const contents = await templates.capture(id);
      if (
        !alive ||
        !templates.enabled() ||
        templates.userId() !== viewer ||
        props.project.id !== id
      )
        return;
      openDialog(
        ProjectTemplateEditorDialog,
        {
          capabilities: templates,
          context,
          definitions: definitions.properties(),
          contents,
        },
        { owner }
      );
    } catch {
      if (
        alive &&
        templates.enabled() &&
        templates.userId() === viewer &&
        props.project.id === id
      )
        toast.failure(t('create.projectTemplateError'));
    } finally {
      if (alive) setCapturingTemplate(false);
    }
  };
  const actions: ProjectTitleMenuActions = {
    openInNewSplit: {
      label: () => t('entityActions.openInNewSplit'),
      icon: SquaresFourIcon,
      action: () =>
        openProject(layout, props.project.id, {
          section: props.section,
          newSplit: true,
        }),
      condition: () => globalSplitManager()?.canAppendSplit() ?? false,
    },
    rename: {
      label: () => t('entityActions.rename'),
      icon: RenameIcon,
      group: 'file',
      action: () => {
        openDialog(
          RenameDialog,
          {},
          {
            owner,
            key: `project-title:rename:${props.project.id}`,
          }
        );
      },
      condition: () => canEditProject(props.project),
    },
    moveToFolder: {
      label: () => t('drive.moveProjectToFolder'),
      icon: FolderIcon,
      group: 'file',
      action: () => {
        openDialog(
          MoveFolderDialog,
          {},
          {
            owner,
            key: `project-title:move:${props.project.id}`,
          }
        );
      },
      condition: () =>
        !projectFoldersFlag().loading &&
        projectFoldersFlag().enabled &&
        canDeleteProject(props.project) &&
        Boolean(props.commands.moveToFolder),
    },
    saveTemplate: {
      label: () => t('create.projectTemplateSaveAs'),
      icon: LayoutIcon,
      group: 'file',
      condition: () =>
        Boolean(context.templates?.enabled()) &&
        !capturingTemplate() &&
        !definitions.loading(),
      action: () => fireAndForget(saveAsTemplate(), 'project-templates'),
    },
    status: optionTool(
      SYSTEM_PROPERTY_IDS.STATUS,
      t('entityActions.setStatus')
    ),
    priority: optionTool(
      SYSTEM_PROPERTY_IDS.PRIORITY,
      t('entityActions.setPriority')
    ),
    share: {
      label: () => t('entityActions.share'),
      icon: ShareIcon,
      group: 'sharing',
      action: props.onShare,
    },
    remove: {
      label: () => t('entityActions.delete'),
      icon: TrashIcon,
      group: 'delete',
      action: () => {
        openDialog(
          DeleteDialog,
          {},
          {
            owner,
            key: `project-title:delete:${props.project.id}`,
          }
        );
      },
      condition: () => canDeleteProject(props.project),
    },
  };
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <ProjectTitleMenuView project={props.project} actions={actions} />
      }
    >
      <MobileProjectTitleMenu project={props.project} actions={actions} />
    </Show>
  );
}
