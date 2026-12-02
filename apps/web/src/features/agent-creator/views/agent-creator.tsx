import { t } from '@app/lib/i18n';
import { useSplitDisplayName } from '@components/app/split-layout/layoutUtils';
import { CreatorSteps } from '../components/creator-steps';
import { type AgentCreatorModel, CreatorForm } from './shared/creator-form';

/**
 * The agent creator in a desktop pane: a centered column with the title,
 * the steps and the current step, over a footer bar with Back and Next.
 */
export function AgentCreator(props: { model: AgentCreatorModel }) {
  useSplitDisplayName(() => t('agentCreator.title'));
  return (
    <CreatorForm
      model={props.model}
      footerShowsStep
      layout={({ body, footer }) => (
        <>
          <div class="min-h-0 flex-1 overflow-y-auto">
            <div class="mx-auto flex w-full max-w-md flex-col gap-6 px-5 py-10">
              <header class="flex flex-col gap-1.5">
                <h1 class="text-lg font-semibold text-ink">
                  {t('agentCreator.title')}
                </h1>
                <p class="text-sm text-ink-muted text-pretty">
                  {t('agentCreator.description')}
                </p>
              </header>
              <CreatorSteps step={props.model.creator.state.step} />
              {body}
            </div>
          </div>
          <div class="shrink-0 border-t border-edge-muted">
            <div class="mx-auto w-full max-w-md px-5 py-3">{footer}</div>
          </div>
        </>
      )}
    />
  );
}
