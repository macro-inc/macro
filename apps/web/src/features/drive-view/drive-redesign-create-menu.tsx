import { CreateMenuItem } from '@app/components/view-shell/CreateMenuItem';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import {
  CREATABLE_BLOCKS,
  type CreatableName,
  useCreatableEnabled,
} from '@app/features/command/Launcher';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { type TranslationKey, t } from '@app/lib/i18n';
import {
  ContextMenuContent,
  ContextMenuTrigger,
} from '@core/component/ContextMenu';
import { enableNewCreateMenu } from '@core/constant/featureFlags';
import CubeIcon from '@icon/system/regular/cube.svg';
import FileIcon from '@icon/system/regular/file.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Dropdown } from '@ui';
import { For, type ParentProps, Show } from 'solid-js';
import { KeepTextFieldMenu } from './components/redesign/keep-text-field-menu';
import { useDriveView } from './context/drive-context';
import { useDriveRedesign } from './context/drive-redesign-context';
import { driveCreateDestinationLabel } from './core/location-label';

const CREATION_DESCRIPTIONS: Partial<Record<CreatableName, TranslationKey>> = {
  md: 'create.guideDocument',
  snippet: 'create.guideSnippet',
  spreadsheet: 'create.guideSpreadsheet',
  canvas: 'create.guideCanvas',
  slides: 'create.guideSlides',
  code: 'create.guideCode',
  project: 'create.guideFolderProject',
  database: 'create.guideDatabase',
  form: 'create.guideForm',
};

const COMPACT_CREATABLE_BLOCKS: readonly CreatableName[] = [
  'md',
  'snippet',
  'spreadsheet',
  'canvas',
  'slides',
  'code',
  'project',
  'database',
  'form',
];

const CREATABLE_ORDER: readonly CreatableName[] = [
  'md',
  'spreadsheet',
  'canvas',
  'slides',
  'database',
  'form',
  'code',
  'snippet',
];

/** Compact single-line Drive create menu (default when `enable-new-create-menu` is off). */
function DriveCompactCreateMenuItems(props: {
  onStartInlineFolder: () => void;
}) {
  const { state, sidebar, actions } = useDriveView();
  const { host } = useDriveRedesign();
  const isEnabled = useCreatableEnabled();

  const destination = () =>
    driveCreateDestinationLabel(state.projectId(), sidebar.folders());

  const options = () =>
    CREATABLE_BLOCKS.filter(
      (block) =>
        COMPACT_CREATABLE_BLOCKS.includes(block.blockName) &&
        isEnabled(block.blockName)
    );

  const select = (blockName: CreatableName) => {
    if (blockName === 'project') {
      props.onStartInlineFolder();
      return;
    }
    host.createNewItem(blockName);
  };

  return (
    <>
      <Dropdown.Group>
        <Dropdown.GroupLabel class="min-w-0 gap-1.5">
          <span class="shrink-0">{t('create.createIn')}</span>
          <FolderIcon aria-hidden="true" class="size-3.5 shrink-0" />
          <span class="min-w-0 truncate font-medium text-ink-muted">
            {destination()}
          </span>
        </Dropdown.GroupLabel>
        <For each={options()}>
          {(option) => (
            <CreateMenuItem
              icon={option.icon ?? FileIcon}
              title={option.label}
              description={t(
                CREATION_DESCRIPTIONS[option.blockName] ??
                  'create.guideInThisFolder'
              )}
              singleLine
              onSelect={() => select(option.blockName)}
            />
          )}
        </For>
      </Dropdown.Group>
      <Dropdown.Group>
        <CreateMenuItem
          icon={UploadIcon}
          title={t('create.uploadFiles')}
          description={t('create.guideUploadFiles')}
          singleLine
          onSelect={actions.uploadFiles}
        />
        <CreateMenuItem
          icon={FolderIcon}
          title={t('create.uploadFolder')}
          description={t('create.guideUploadFolder')}
          singleLine
          onSelect={actions.uploadFolder}
        />
      </Dropdown.Group>
    </>
  );
}

/** Every creation choice in the current Drive location, in menu groups. */
function DriveCreateMenuItems(props: { onStartInlineFolder: () => void }) {
  const { state, sidebar, actions, projectFoldersEnabled } = useDriveView();
  const { host } = useDriveRedesign();
  const isEnabled = useCreatableEnabled();

  const destination = () =>
    driveCreateDestinationLabel(state.projectId(), sidebar.folders());

  const options = () =>
    CREATABLE_ORDER.flatMap((blockName) => {
      const found = CREATABLE_BLOCKS.find(
        (block) => block.blockName === blockName
      );
      if (!found || !isEnabled(found.blockName)) return [];
      return [found];
    });

  return (
    <>
      <Dropdown.Group>
        <Dropdown.GroupLabel class="min-w-0 gap-1.5">
          <span class="shrink-0">{t('create.createIn')}</span>
          <FolderIcon aria-hidden="true" class="size-3.5 shrink-0" />
          <span class="min-w-0 truncate font-medium text-ink-muted">
            {destination()}
          </span>
        </Dropdown.GroupLabel>
        <CreateMenuItem
          icon={FolderPlusIcon}
          title={t('drive.newFolderInline')}
          description={t('create.guideFolderProject')}
          onSelect={props.onStartInlineFolder}
        />
        <Show
          when={
            projectFoldersEnabled?.() && host.openCreateProject
              ? host.openCreateProject
              : undefined
          }
        >
          {(openCreateProject) => (
            <CreateMenuItem
              icon={CubeIcon}
              title={t('drive.newProject')}
              description={t('drive.newProjectDescription')}
              onSelect={() => openCreateProject()(state.projectId() ?? null)}
            />
          )}
        </Show>
        <CreateMenuItem
          icon={FolderIcon}
          title={t('drive.newFolderWithFiles')}
          description={t('create.guideUploadFolder')}
          onSelect={() =>
            host.openCreateFolderWithFiles(state.projectId() ?? null)
          }
        />
      </Dropdown.Group>
      <Dropdown.Group>
        <For each={options()}>
          {(option) => (
            <CreateMenuItem
              icon={option.icon ?? FileIcon}
              title={option.label}
              description={t(
                CREATION_DESCRIPTIONS[option.blockName] ??
                  'create.guideInThisFolder'
              )}
              onSelect={() => host.createNewItem(option.blockName)}
            />
          )}
        </For>
      </Dropdown.Group>
      <Dropdown.Group>
        <CreateMenuItem
          icon={UploadIcon}
          title={t('drive.uploadFiles')}
          description={t('create.guideUploadFiles')}
          onSelect={actions.uploadFiles}
        />
        <CreateMenuItem
          icon={FolderIcon}
          title={t('drive.uploadFolder')}
          description={t('create.guideUploadFolder')}
          onSelect={actions.uploadFolder}
        />
      </Dropdown.Group>
    </>
  );
}

/**
 * Redesigned Drive "New" menu: compact single-line menu by default, or the
 * tall subtext variant (inline folder, project, folder-with-files at top)
 * when `enable-new-create-menu` is enabled.
 */
export function DriveRedesignCreateMenu(props: {
  presentation?: 'sidebar' | 'toolbar';
  onStartInlineFolder: () => void;
}) {
  const { state, sidebar } = useDriveView();
  const newCreateMenuFlag = useFeatureFlag(enableNewCreateMenu);
  const showNewCreateMenu = () =>
    !newCreateMenuFlag().loading && newCreateMenuFlag().enabled;

  const isToolbar = () => props.presentation === 'toolbar';
  const label = () =>
    t('create.newFileOrFolderIn', {
      destination: driveCreateDestinationLabel(
        state.projectId(),
        sidebar.folders()
      ),
    });

  return (
    <Dropdown placement={isToolbar() ? 'bottom-end' : 'bottom-start'}>
      <Dropdown.Trigger
        as={ViewCreateButton}
        presentation={props.presentation ?? 'sidebar'}
        menu
        aria-label={label()}
      />
      <Dropdown.Content
        class={
          showNewCreateMenu()
            ? 'max-h-[75vh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto'
            : 'max-h-[70vh] w-[32rem] max-w-[calc(100vw-2rem)] overflow-y-auto'
        }
      >
        <Show
          when={showNewCreateMenu()}
          fallback={
            <DriveCompactCreateMenuItems
              onStartInlineFolder={props.onStartInlineFolder}
            />
          }
        >
          <DriveCreateMenuItems
            onStartInlineFolder={props.onStartInlineFolder}
          />
        </Show>
      </Dropdown.Content>
    </Dropdown>
  );
}

/**
 * The same creation choices on a right-click of the space around Drive's
 * items. Items open their own menus, which stop the event before it gets
 * here; so do text fields, which keep the browser's menu. Starred and Trash
 * rows have no item menu, so those tabs turn this one off.
 */
export function DriveCreateContextMenu(
  props: ParentProps<{
    disabled?: boolean;
    onStartInlineFolder: () => void;
  }>
) {
  const newCreateMenuFlag = useFeatureFlag(enableNewCreateMenu);
  const showNewCreateMenu = () =>
    !newCreateMenuFlag().loading && newCreateMenuFlag().enabled;

  return (
    <ContextMenu>
      <ContextMenuTrigger
        as="div"
        class="flex size-full min-h-0 min-w-0 flex-col"
        disabled={props.disabled}
        data-drive-create-menu-area=""
      >
        <KeepTextFieldMenu>{props.children}</KeepTextFieldMenu>
      </ContextMenuTrigger>
      <ContextMenu.Portal>
        <ContextMenuContent
          class={
            showNewCreateMenu()
              ? 'max-h-[75vh] w-80 max-w-[calc(100vw-2rem)]'
              : 'max-h-[70vh] w-[32rem] max-w-[calc(100vw-2rem)]'
          }
        >
          <Show
            when={showNewCreateMenu()}
            fallback={
              <DriveCompactCreateMenuItems
                onStartInlineFolder={props.onStartInlineFolder}
              />
            }
          >
            <DriveCreateMenuItems
              onStartInlineFolder={props.onStartInlineFolder}
            />
          </Show>
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  );
}
