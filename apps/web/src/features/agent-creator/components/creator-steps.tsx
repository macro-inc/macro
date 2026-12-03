import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import { StepBar } from '../../settings/computers/components/step-bar';
import { CREATOR_STEPS, type CreatorStep } from '../core/steps';

export function stepLabel(step: CreatorStep): string {
  return match(step)
    .with('name', () => t('agentCreator.stepName'))
    .with('face', () => t('agentCreator.stepFace'))
    .with('role', () => t('agentCreator.stepRole'))
    .with('personality', () => t('agentCreator.stepPersonality'))
    .with('confirm', () => t('agentCreator.stepConfirm'))
    .exhaustive();
}

/** Where the creator is, in the same step bar as computer setup. */
export function CreatorSteps(props: { step: CreatorStep }) {
  const current = () => CREATOR_STEPS.indexOf(props.step);
  return (
    <StepBar
      label={t('agentCreator.steps')}
      steps={CREATOR_STEPS.map((step, index) => ({
        label: stepLabel(step),
        state:
          index < current()
            ? 'done'
            : index === current()
              ? 'current'
              : 'upcoming',
      }))}
    />
  );
}
