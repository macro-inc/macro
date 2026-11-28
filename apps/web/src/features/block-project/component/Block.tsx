import {
  FolderDropZone,
  useBlockEntityCommands,
} from '@app/features/next-soup/actions';
import {
  createSoupState,
  type SoupState,
} from '@app/features/next-soup/create-soup-state';
import { defineQueryFilters } from '@app/features/next-soup/filters/filter-store';
import {
  entityMatchesProjectMembership,
  soupItemMatchesProjectMembership,
} from '@app/features/next-soup/filters/query-filters';
import { SoupContextProvider } from '@app/features/next-soup/soup-context';
import { SoupViewList } from '@app/features/next-soup/soup-view/soup-view';
import { SoupViewContextProvider } from '@app/features/next-soup/soup-view/soup-view-context';
import type { SoupViewMembership } from '@app/features/next-soup/soup-view/soup-view-item-filter';
import { getIsSpecialProject } from '@block-project/isSpecial';
import { SidePanel } from '@components/app/side-panel';
import { SplitPanelContext } from '@components/app/split-layout/context';
import { useBlockId } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { FileDropOverlay } from '@core/component/FileDropOverlay';
import { toast } from '@core/component/Toast/Toast';
import { fileFolderDrop } from '@core/directive/fileFolderDrop';
import { fileSelector } from '@core/directive/fileSelector';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { blockHotkeyScopeSignal } from '@core/signal/blockElement';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  handleFileFolderDrop,
  type UploadInput,
  uploadFiles,
} from '@core/util/upload';
import { Telemetry } from '@macro-inc/observability';
import { refetchSoupEntity } from '@queries/soup/cache';
import { refetchResources } from '@service-storage/util/refetchResources';
import { type Component, createSignal, Show } from 'solid-js';
import { MobileProjectHeader } from '../views/mobile/project-header';
import { ProjectHeader } from '../views/project-header';
import { useProjectScopedPanel } from './project-scoped-panel';
import { ProjectSidePanelSections } from './sidepanel/ProjectSidePanelSections';

// HACK: prevent lint error on custom directive
false && fileFolderDrop;
false && fileSelector;

const PROJECT_ENTITY_TYPES = ['document', 'task', 'chat', 'project', 'email'];

const Block: Component = () => {
  useBlockEntityCommands();
  const [isDragging, setIsDragging] = createSignal(false);
  const projectId = useBlockId();
  const isSpecialProject = getIsSpecialProject(projectId);

  const handleFileUpload = async (files: UploadInput[]) => {
    if (files.length === 0) return;

    // Don't allow uploads to root or trash
    if (isSpecialProject) {
      toast.failure('Cannot upload files to this location');
      return;
    }

    try {
      const results = await uploadFiles(files, 'dss', {
        projectId,
      });

      const uploads = results.filter((result) => !result.failed);

      // refetch successfully uploaded documents into soup
      const successfulUploads = uploads.filter((result) => !result.pending);
      for (const upload of successfulUploads) {
        if (upload.type === 'document') {
          refetchSoupEntity(upload.documentId, 'document').catch((error) =>
            Telemetry.error(error, { surface: 'project-upload' })
          );
        }
      }
      if (successfulUploads.length > 0) {
        refetchResources();
      }

      // wait for pending folder uploads to finish upload before refetching resources
      const pendingFolderUploads = uploads
        .filter((result) => result.pending)
        .filter((result) => result.type === 'folder')
        .map((result) => result.projectId);
      if (pendingFolderUploads.length > 0) {
        const resolved = await Promise.all(pendingFolderUploads);
        for (const projectId of resolved) {
          if (projectId) {
            refetchSoupEntity(projectId, 'project').catch((error) =>
              Telemetry.error(error, { surface: 'project-upload' })
            );
          }
        }
        refetchResources();
      }
    } catch (error) {
      console.error('Upload error:', error);
      toast.failure('Upload failed. Please try again.');
    }
  };

  const projectSoup = createSoupState({
    initialPredicates: { and: ['project-content'] },
    predicateConfigs: [
      {
        id: 'project-content',
        predicate: (entity: { type: string }) =>
          PROJECT_ENTITY_TYPES.includes(entity.type),
      },
    ],
  });

  return (
    <DocumentBlockContainer>
      <div
        class="size-full flex flex-col relative"
        use:fileFolderDrop={{
          onDragStart: () => setIsDragging(true),
          onDragEnd: () => setIsDragging(false),
          onDrop: (fileEntries, folderEntries) => {
            fireAndForget(
              handleFileFolderDrop(
                fileEntries,
                folderEntries,
                handleFileUpload
              ),
              'project-upload'
            );
          },
          disabled: isSpecialProject,
        }}
      >
        <Show when={isDragging() && !isSpecialProject}>
          <FileDropOverlay>Upload to this folder</FileDropOverlay>
        </Show>
        <FolderDropZone folderId={isSpecialProject ? undefined : projectId}>
          <SidePanel.Layout defaultOpen={false} floating headerToggleSize="md">
            <Show when={!isSpecialProject}>
              <ProjectSidePanelSections />
            </Show>
            <div class="flex size-full min-w-0 flex-col overflow-hidden">
              <Show when={isTouchDevice()} fallback={<ProjectHeader />}>
                <MobileProjectHeader />
              </Show>
              <ProjectEntityList
                projectId={projectId}
                soup={projectSoup}
                // Scope is already attached by the block container so we can use that
                // Change this when we remove blocks
                scopeId={blockHotkeyScopeSignal.get()}
              />
            </div>
          </SidePanel.Layout>
        </FolderDropZone>
      </div>
    </DocumentBlockContainer>
  );
};

// Lands in cached soup query `meta`, so it is built over the plain id rather
// than the component's props (see "Query callback lifetimes" in AGENTS.md).
function projectMembership(projectId: string): SoupViewMembership {
  return {
    item: (item) => soupItemMatchesProjectMembership(item, projectId),
    entity: (entity) => entityMatchesProjectMembership(entity, projectId),
  };
}

type ProjectEntityListProps = {
  scopeId: string;
  projectId: string;
  soup: SoupState;
};

const ProjectEntityList = (props: ProjectEntityListProps) => {
  return (
    <SplitPanelContext.Provider value={useProjectScopedPanel(props.projectId)}>
      <ProjectEntityListContent {...props} />
    </SplitPanelContext.Provider>
  );
};

const ProjectEntityListContent = (props: ProjectEntityListProps) => {
  return (
    <SoupContextProvider soup={props.soup}>
      <SoupViewContextProvider
        soup={props.soup}
        initialEnabled
        membership={
          getIsSpecialProject(props.projectId)
            ? undefined
            : projectMembership(props.projectId)
        }
        initialQuery={defineQueryFilters({
          include: {
            // Filter documents by project
            projectId: [props.projectId],
            // Filter chats by project
            chatProjectId: [props.projectId],
            // Filter projects by project (current project only)
            folderId: [props.projectId],
            // Filter emails by project
            emailProjectId: [props.projectId],
          },
          // Default 'inbox' view would hide archived/outbound-only threads
          emailView: 'all',
        })}
      >
        <SoupViewList
          customScrollbarHidden={true}
          scopeId={props.scopeId}
          uploadProjectId={props.projectId}
        />
      </SoupViewContextProvider>
    </SoupContextProvider>
  );
};

export default Block;
