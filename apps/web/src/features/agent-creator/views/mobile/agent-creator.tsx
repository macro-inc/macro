import { t } from '@app/lib/i18n';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { stepLabel } from '../../components/creator-steps';
import { CREATOR_STEPS, stepNumber } from '../../core/steps';
import { type AgentCreatorModel, CreatorForm } from '../shared/creator-form';

/**
 * The agent creator on a phone or tablet: one page under the header, which
 * names the step, with the footer pinned above the safe area.
 */
export function MobileAgentCreator(props: { model: AgentCreatorModel }) {
  const step = () => props.model.creator.state.step;
  return (
    <>
      <MobileHeader
        trailing={
          <MobileHeader.Island>
            <span class="px-3 text-sm text-ink-muted whitespace-nowrap">
              {t('agentCreator.stepNamed', {
                name: stepLabel(step()),
                step: stepNumber(step()),
                count: CREATOR_STEPS.length,
              })}
            </span>
          </MobileHeader.Island>
        }
      >
        <MobileHeader.Title label={t('agentCreator.title')} />
      </MobileHeader>
      <CreatorForm
        model={props.model}
        footerShowsStep={false}
        layout={({ body, footer }) => (
          <>
            <div class="min-h-0 flex-1 overflow-y-auto pt-(--mobile-content-inset-top)">
              <div class="flex flex-col gap-5 px-4 py-5">{body}</div>
            </div>
            <div class="shrink-0 border-t border-edge-muted px-4 pt-3 pb-[max(var(--safe-bottom,0px),0.75rem)]">
              {footer}
            </div>
          </>
        )}
      />
    </>
  );
}
