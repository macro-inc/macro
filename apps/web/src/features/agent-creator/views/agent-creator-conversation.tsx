import { t } from '@app/lib/i18n';
import type { JSX } from 'solid-js';
import { CreatorSteps } from '../components/creator-steps';
import { type AgentCreatorModel, CreatorForm } from './shared/creator-form';

/**
 * The creator as a DM with the agent being invited: where its conversation
 * will be, its face and name over the current step, together and compact.
 * Add turns it into the agent's DM.
 */
export function AgentCreatorConversation(props: {
  model: AgentCreatorModel;
  name: string;
  face: JSX.Element;
}) {
  return (
    <div
      data-agent-creator
      class="relative flex size-full min-h-0 flex-col panel"
    >
      <div class="flex min-h-0 grow flex-col overflow-y-auto px-3 py-6 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1rem)] touch:pb-[calc(var(--mobile-content-inset-bottom,var(--safe-bottom,0px))+0.75rem)]">
        <div class="m-auto flex w-full max-w-xl flex-col gap-5">
          <div class="flex flex-col items-center gap-1.5 text-center">
            <div class="mb-1 size-14 shrink-0">{props.face}</div>
            <h2 class="max-w-full truncate text-lg font-semibold text-ink">
              {props.name}
            </h2>
            <p class="max-w-sm text-sm text-pretty text-ink-muted">
              {t('agentCreator.description')}
            </p>
          </div>
          <CreatorForm
            model={props.model}
            footerShowsStep
            layout={({ body, footer }) => (
              <div class="flex flex-col gap-4 rounded-2xl border border-edge-muted bg-panel p-4 shadow-sm">
                <CreatorSteps step={props.model.creator.state.step} />
                {body}
                {footer}
              </div>
            )}
          />
        </div>
      </div>
    </div>
  );
}
