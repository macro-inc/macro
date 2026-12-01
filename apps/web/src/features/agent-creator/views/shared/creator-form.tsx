import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { PaymentCard } from '@service-auth/computers';
import { type JSX, Match, Switch } from 'solid-js';
import { AddNotice } from '../../components/add-notice';
import {
  type ConfirmComputer,
  ConfirmStep,
} from '../../components/confirm-step';
import { CreatorFooter } from '../../components/creator-footer';
import { NameStep } from '../../components/name-step';
import type { AgentCreator } from '../../primitives/create-agent-creator';

/** What both creator views render from. */
export type AgentCreatorModel = {
  creator: AgentCreator;
  computer: () => ConfirmComputer;
  card: () => PaymentCard | null | undefined;
  perMinute: () => string;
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

  const body = (
    <Switch>
      <Match when={creator().state.step === 'name'}>
        <NameStep
          name={creator().state.name}
          onName={creator().setName}
          problem={creator().nameProblem()}
          asked={creator().state.nameAsked}
          initialOf={props.model.initialOf}
          ref={(input) => {
            nameInput = input;
          }}
        />
      </Match>
      <Match when={creator().state.step === 'confirm'}>
        <ConfirmStep
          name={creator().state.name}
          initial={props.model.initialOf(creator().state.name.trim())}
          computer={props.model.computer()}
          perMinute={props.model.perMinute()}
          card={props.model.card()}
          onUpdateCard={creator().updateCard}
          notice={
            <AddNotice
              state={creator().state.add}
              onUpdateCard={creator().updateCard}
            />
          }
        />
      </Match>
    </Switch>
  );

  const footer = (
    <CreatorFooter
      step={creator().state.step}
      busy={creator().busy()}
      onBack={creator().back}
      showStep={props.footerShowsStep}
    />
  );

  return (
    <form
      class="flex h-full min-h-0 flex-col"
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
