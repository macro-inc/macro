import { t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import { Button } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { TaskComposerController } from '../../task-composer/primitives/task-composer';
import { TemplateNameStrip } from '../../templates/components/template-name-strip';
import { TemplateDropdown } from '../../templates/components/template-picker';
import {
  templateControlsScope,
  useTaskTemplateControls,
} from './shared/task-template-controls';

/** Desktop template controls; the composer owns the selected template. */
export function TaskTemplateControls(props: {
  composer: TaskComposerController;
}) {
  const viewerId = useUserId();
  return (
    <Show when={templateControlsScope(props.composer, viewerId)} keyed>
      {(_scope) => (
        <ScopedTaskTemplateControls
          composer={props.composer}
          viewerId={viewerId}
        />
      )}
    </Show>
  );
}

function ScopedTaskTemplateControls(props: {
  composer: TaskComposerController;
  viewerId: ReturnType<typeof useUserId>;
}) {
  const [dropdownOpen, setDropdownOpen] = createSignal(false);
  const { controls, pickerProps } = useTaskTemplateControls({
    ...props,
    isPickerOpen: dropdownOpen,
  });
  const changeDropdownOpen = (open: boolean) => {
    if (open && !controls.canUse()) return;
    setDropdownOpen(open);
  };
  return (
    <div class="min-w-0 flex-1 flex items-center justify-between gap-2">
      <Show
        when={props.composer.isTemplateMode()}
        fallback={
          <TemplateDropdown
            {...pickerProps()}
            open={dropdownOpen()}
            onOpenChange={changeDropdownOpen}
            disabled={!controls.canUse() || !props.composer.definitionsReady()}
          />
        }
      >
        <TemplateNameStrip
          mode={() => {
            const kind = props.composer.templateSelection().kind;
            return kind === 'new' || kind === 'editing' ? kind : null;
          }}
          name={() => {
            const selection = props.composer.templateSelection();
            return selection.kind === 'new' || selection.kind === 'editing'
              ? selection.name
              : '';
          }}
          teamId={() => {
            const selection = props.composer.templateSelection();
            if (selection.kind === 'new') return selection.teamId;
            if (selection.kind === 'editing') return selection.template.teamId;
            return null;
          }}
          team={props.composer.team}
          saving={props.composer.isSavingTemplate}
          onNameChange={props.composer.setTemplateName}
          onTeamIdChange={props.composer.setTemplateTeamId}
        />
        <Show
          when={
            props.composer.templateSelection().kind === 'editing' &&
            controls.selectedCanManage()
          }
        >
          <Button
            variant="secondary"
            size="xs"
            aria-label={t('create.taskTemplateDelete')}
            tooltip={t('create.taskTemplateDelete')}
            disabled={props.composer.isSavingTemplate()}
            onClick={controls.remove}
          >
            {t('create.taskTemplateDelete')}
          </Button>
        </Show>
      </Show>
    </div>
  );
}
