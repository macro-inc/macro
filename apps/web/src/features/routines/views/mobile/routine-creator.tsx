import { t } from '@app/lib/i18n';
import { useSplitDisplayName } from '@components/app/split-layout/layoutUtils';
import { children, type JSX, Show } from 'solid-js';

/** The phone sheet starts an AI draft from a prompt. */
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
        class="text-base font-semibold tracking-[-0.01em] text-ink outline-none"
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
