import { t } from '@app/lib/i18n';
import { useSplitDisplayName } from '@components/app/split-layout/layoutUtils';
import { Button, TextField } from '@ui';
import { children, type JSX, Show } from 'solid-js';
import type { RoutinePromptControls } from '../../components/routine-describe';

/** The phone sheet is a prompt with a manual path into the editor. */
export function MobileRoutineCreatorView(props: {
  describe: JSX.Element;
  drafting?: JSX.Element;
}) {
  const title = () => t('routinesList.newRoutine');
  useSplitDisplayName(title);
  const drafting = children(() => props.drafting);

  return (
    <div class="grid min-w-0 gap-4 px-4 pb-2 pt-1">
      <h2
        class="text-lg font-semibold text-ink outline-none"
        tabIndex={-1}
        autofocus
      >
        {title()}
      </h2>
      <Show when={drafting()} fallback={props.describe}>
        {drafting()}
      </Show>
    </div>
  );
}

export function MobileRoutinePrompt(
  props: RoutinePromptControls & { onStartFresh(): void }
) {
  return (
    <div class="grid min-w-0 gap-4">
      <TextField
        value={props.value}
        onChange={props.onInput}
        disabled={props.disabled}
      >
        <TextField.Label class="text-sm font-medium text-ink">
          {t('routineDrafts.whatAndWhen')}
        </TextField.Label>
        <TextField.TextArea
          rows={3}
          placeholder={t('routineDrafts.tryExample', {
            example: t('routineDrafts.exampleTasks'),
          })}
        />
      </TextField>
      <div class="flex flex-wrap items-center justify-between gap-2">
        <Button
          size="md"
          variant="ghost"
          class="min-h-11"
          disabled={props.pending}
          onClick={props.onStartFresh}
        >
          {t('routineDrafts.setUpManually')}
        </Button>
        <Button
          size="md"
          variant="primary"
          class="min-h-11"
          disabled={props.disabled || !props.value.trim()}
          onClick={props.onSubmit}
        >
          {t(
            props.pending
              ? 'routineDrafts.draftingRequest'
              : 'routineDrafts.draftWithAi'
          )}
        </Button>
      </div>
    </div>
  );
}
