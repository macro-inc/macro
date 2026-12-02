import { t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import { Button, Dialog, EntityComposer } from '@ui';
import { Show } from 'solid-js';
import { useTaskTemplateControls } from '../../task-templates/views/shared/task-template-controls';
import { TemplateNameStrip } from '../../templates/components/template-name-strip';
import { createTemplateDiscardGuard } from '../../templates/views/shared/template-discard';
import type { TaskComposerController } from '../primitives/task-composer';
import { TaskComposerParts } from './shared/task-composer-parts';

/** The workflow retains the underlying task; this dialog owns only the editor surface. */
export function TaskTemplateEditorDialog(props: {
  composer: TaskComposerController;
}) {
  const composer = props.composer;
  const { controls } = useTaskTemplateControls({
    composer,
    viewerId: useUserId(),
    isPickerOpen: () => false,
  });
  const close = createTemplateDiscardGuard({
    dirty: composer.hasUnsavedTemplateChanges,
    pending: composer.isSavingTemplate,
    discard: composer.cancelTemplateEdit,
  });
  return (
    <Dialog
      open={composer.isTemplateMode()}
      onOpenChange={(open) => {
        if (!open) close();
      }}
      aria-label={t(
        composer.templateSelection().kind === 'new'
          ? 'create.taskTemplateNew'
          : 'create.taskTemplateEdit'
      )}
      class="w-[min(48rem,calc(100vw-2rem))] max-h-[90dvh] p-0 overflow-auto"
    >
      <TaskComposerParts.Root composer={composer}>
        <EntityComposer.Header>
          <TemplateNameStrip
            mode={() =>
              composer.templateSelection().kind === 'new' ? 'new' : 'editing'
            }
            name={() => {
              const selection = composer.templateSelection();
              return selection.kind === 'new' || selection.kind === 'editing'
                ? selection.name
                : '';
            }}
            teamId={() => {
              const selection = composer.templateSelection();
              return selection.kind === 'new'
                ? selection.teamId
                : selection.kind === 'editing'
                  ? selection.template.teamId
                  : null;
            }}
            team={composer.team}
            saving={composer.isSavingTemplate}
            onNameChange={composer.setTemplateName}
            onTeamIdChange={composer.setTemplateTeamId}
          />
          <EntityComposer.Close
            onClick={close}
            disabled={composer.isSavingTemplate()}
          />
        </EntityComposer.Header>
        <EntityComposer.Main inert={composer.isSavingTemplate()}>
          <TaskComposerParts.Title />
          <TaskComposerParts.Body />
          <TaskComposerParts.Properties />
          <TaskComposerParts.ShareToggle />
        </EntityComposer.Main>
        <TaskComposerParts.ErrorMessage />
        <EntityComposer.Footer class="flex-nowrap items-center justify-between gap-2">
          <div class="min-w-0 flex-1">
            <Show
              when={
                composer.templateSelection().kind === 'editing' &&
                controls.selectedCanManage()
              }
            >
              <Button
                variant="danger-ghost"
                size="sm"
                class="min-w-0 max-w-full"
                disabled={composer.isSavingTemplate()}
                onClick={controls.remove}
              >
                <span class="min-w-0 truncate">
                  {t('create.taskTemplateDelete')}
                </span>
              </Button>
            </Show>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <Button
              variant="ghost"
              size="sm"
              disabled={composer.isSavingTemplate()}
              onClick={close}
            >
              {t('create.taskTemplateCancel')}
            </Button>
            <TaskComposerParts.Submit />
          </div>
        </EntityComposer.Footer>
      </TaskComposerParts.Root>
    </Dialog>
  );
}
