import { useUserId } from '@core/context/user';
import { createSignal, Show } from 'solid-js';
import type { TaskComposerController } from '../../task-composer/primitives/task-composer';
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
      <TemplateDropdown
        {...pickerProps()}
        open={dropdownOpen()}
        onOpenChange={changeDropdownOpen}
        disabled={!controls.canUse() || !props.composer.definitionsReady()}
      />
    </div>
  );
}
