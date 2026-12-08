import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { cn } from '@ui';
import { For, type JSX } from 'solid-js';
import { match } from 'ts-pattern';
import { AddNotice } from '../../components/add-notice';
import {
  FaceStep,
  PersonalityStep,
  RoleStep,
} from '../../components/character-steps';
import {
  type ConfirmComputer,
  ConfirmStep,
} from '../../components/confirm-step';
import { CreatorFooter } from '../../components/creator-footer';
import { NameStep } from '../../components/name-step';
import { CREATOR_STEPS, type CreatorStep } from '../../core/steps';
import type { AgentCreator } from '../../primitives/create-agent-creator';

/** What both creator views render from. */
export type AgentCreatorModel = {
  creator: AgentCreator;
  computer: () => ConfirmComputer;
  /** The letter an agent's avatar draws for its name. */
  initialOf: (name: string) => string;
};

/**
 * The creator's form: the current step's fields in `body`'s place and the
 * footer in `footer`'s, so each view lays them out. Submitting moves to the
 * next step, or adds the agent on the last.
 */
export function CreatorForm(props: {
  model: AgentCreatorModel;
  /** The footer says the step (desktop); a phone's header says it instead. */
  footerShowsStep: boolean;
  onCancel?: () => void;
  canDismiss?: boolean;
  layout: (parts: { body: JSX.Element; footer: JSX.Element }) => JSX.Element;
}) {
  const creator = () => props.model.creator;
  let nameInput: HTMLInputElement | undefined;

  const submit = () => {
    const current = creator();
    if (current.busy()) return;
    if (current.state.step === 'confirm') {
      fireAndForget(current.add(), 'agent-creator.add');
      return;
    }
    if (!current.next()) nameInput?.focus();
  };

  const stepBody = (step: CreatorStep): JSX.Element =>
    match(step)
      .with('name', () => (
        <NameStep
          name={creator().state.name}
          face={creator().state.face}
          onName={creator().setName}
          problem={creator().nameProblem()}
          asked={creator().state.nameAsked}
          initialOf={props.model.initialOf}
          ref={(input) => {
            nameInput = input;
          }}
        />
      ))
      .with('face', () => (
        <FaceStep
          face={creator().state.face}
          onFace={creator().setFace}
          initial={props.model.initialOf(creator().state.name.trim())}
          store={creator().state.faceStore}
          onRetry={() => creator().next()}
          onSkip={creator().continueWithoutPicture}
        />
      ))
      .with('role', () => (
        <RoleStep role={creator().state.role} onRole={creator().setRole} />
      ))
      .with('personality', () => (
        <PersonalityStep
          personality={creator().state.personality}
          onPersonality={creator().setPersonality}
        />
      ))
      .with('confirm', () => (
        <ConfirmStep
          name={creator().state.name}
          face={creator().state.face}
          role={creator().state.role}
          initial={props.model.initialOf(creator().state.name.trim())}
          computer={props.model.computer()}
          notice={<AddNotice state={creator().state.add} />}
        />
      ))
      .exhaustive();

  // Every step sits in the same grid cell and only the current one shows, so
  // the card is as tall as its tallest step on each of them and the footer
  // never moves between steps.
  const body = (
    <div class="grid">
      <For each={CREATOR_STEPS}>
        {(step) => {
          const current = () => creator().state.step === step;
          return (
            <div
              data-agent-creator-step={step}
              class={cn(
                'col-start-1 row-start-1 min-w-0 self-start',
                !current() && 'invisible'
              )}
              aria-hidden={!current() || undefined}
              inert={!current()}
            >
              {stepBody(step)}
            </div>
          );
        }}
      </For>
    </div>
  );

  const footer = (
    <CreatorFooter
      step={creator().state.step}
      busy={creator().busy()}
      onBack={creator().back}
      canGoBack={creator().canGoBack()}
      onCancel={props.onCancel}
      canDismiss={props.canDismiss}
      showStep={props.footerShowsStep}
    />
  );

  return (
    <form
      class="flex min-h-0 flex-col"
      aria-label={t('agentCreator.title')}
      noValidate
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      {props.layout({ body, footer })}
    </form>
  );
}
