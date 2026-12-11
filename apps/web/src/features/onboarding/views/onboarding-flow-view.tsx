import { LOCAL_ONLY } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  createEffect,
  createSignal,
  Match,
  onCleanup,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { BypassButton } from '../components/bypass-button';
import {
  animateStepChange,
  focusStepHeading,
} from '../components/motion/step-change';
import { OnboardingShell } from '../components/onboarding-shell';
import { StepFallback } from '../components/step-fallback';
import { OnboardingTrustDetails } from '../components/trust-details';
import { useOnboardingContext } from '../context/onboarding-context';
import type { CheckoutHandoff, CheckoutReturn } from '../core/checkout';
import { canBypassOnboarding } from '../core/staff';
import {
  isStoryStep,
  type OnboardingStep,
  previousOnboardingStep,
  type StepOutcome,
} from '../core/steps';
import { joinedTeamName, type Welcome } from '../core/team';
import { createFlowFinish } from '../primitives/flow-finish';
import { createOnboardingFlow } from '../primitives/onboarding-flow';
import { EmailStep } from './email-step';
import { PlanComparisonView } from './plan-comparison-view';
import { type InviteOfferSlot, PlanStep } from './plan-step';
import { RoutinesStep } from './routines-step';
import { StoryStageView } from './story-stage-view';
import { TeamStep } from './team-step';
import { ToolsStep } from './tools-step';

/** The signed-in onboarding steps, from the workspace slides to the trial offer. */
export function OnboardingFlowView(props: {
  /** A deep link to land on after onboarding. */
  next: string | undefined;
  /** Raw `?step` from the entry link. Unknown values are ignored. */
  step?: string;
  checkoutReturn: CheckoutReturn | undefined;
  onNavigate: (target: string) => void;
  /**
   * Called instead of `onNavigate` once onboarding completes, with where the
   * app would go; the host shows something first. Defaults to `onNavigate`.
   */
  onFinished?: (target: string) => void;
  /** Hands hosted checkout to the browser and says whether the page stays. */
  onRedirect: (url: string) => CheckoutHandoff;
  onSignedOut: () => void;
  /** Shown instead of the trial to an account holding an invite promotion. */
  renderInviteOffer: InviteOfferSlot;
}) {
  const context = useOnboardingContext();
  const emailAccounts = context.createEmailAccounts();
  // Read once for the completion rollup; only the tools step polls.
  const connectedTools = context.createConnectedTools({ poll: false });
  const record = context.createOnboardingRecord();
  const teamDirectory = context.createTeamDirectory({
    domain: () => undefined,
    ownEmail: () => undefined,
  });
  // The work step may offer Outlook or IMAP beside Google; Read more covers them.
  const outlookAvailable = context.createOutlookAvailability();
  const suggestedImapAddress = context.createImapSuggestion();

  const finish = createFlowFinish(context, {
    next: () => props.next,
    onNavigate: (target) => (props.onFinished ?? props.onNavigate)(target),
    onRedirect: props.onRedirect,
    completionRollup: () => {
      const accounts = emailAccounts.accounts();
      return {
        emails_connected: accounts.t === 'ready' ? accounts.value.length : 0,
        connectors_connected: [...connectedTools.connected()],
      };
    },
  });
  const flow = createOnboardingFlow(context, {
    checkoutReturn: () => props.checkoutReturn,
    requestedStep: () => props.step,
    record,
    signupMethod: () => {
      const accounts = emailAccounts.accounts();
      if (accounts.t !== 'ready') return undefined;
      return accounts.value.length > 0 ? 'google' : 'email_code';
    },
    finishing: finish.finishing,
  });

  // The person's first generation starts as soon as an inbox is connected,
  // whether or not the flow ends with the routines step; the server runs it
  // once per person, so once here is enough.
  let generationStarted = false;
  createEffect(() => {
    if (generationStarted || !context.suggestionGenerationEnabled()) return;
    const accounts = emailAccounts.accounts();
    if (accounts.t !== 'ready' || accounts.value.length === 0) return;
    generationStarted = true;
    context.startSuggestionGeneration();
  });

  // Leaving is the host's decision; the flow only reports why.
  createEffect(() => {
    const status = flow.status();
    if (status.t === 'signed-out') props.onSignedOut();
    else if (status.t === 'complete') props.onNavigate(finish.afterTarget());
  });

  let content!: HTMLDivElement;
  let stopMotion: (() => void) | undefined;
  onCleanup(() => stopMotion?.());

  const step = () => {
    const status = flow.status();
    return status.t === 'active' ? status.step : undefined;
  };
  const storyStep = () => {
    const current = step();
    return current && isStoryStep(current) ? current : undefined;
  };

  const goTo = (next: OnboardingStep | undefined) => {
    const current = step();
    if (!next || !current || next === current) return;
    if (current === 'work') flow.consumeSignupProvider();
    stopMotion?.();
    stopMotion = animateStepChange(content, current, next, () => {
      flow.commit(next);
      queueMicrotask(() => focusStepHeading(content));
    });
  };
  // Someone who already joined a team (invite link or domain) has nothing to
  // do on the team step, so the flow passes over it in both directions.
  const passesTeam = (target: OnboardingStep | undefined) => {
    const teams = teamDirectory.teams();
    return target === 'team' && teams.t === 'ready' && teams.value.length > 0;
  };
  // Someone who already joined a team is welcomed to it instead of being asked
  // to create a workspace. The welcome waits for the team list so it never
  // flashes the creation copy first. When the list can't be read (offline, or
  // the read failed) it welcomes them to Macro, promising neither, rather
  // than holding up setup.
  const welcome = (): Welcome => {
    const teams = teamDirectory.teams();
    if (teams.t === 'error') return { t: 'unknown' };
    const viewer = context.viewer();
    if (teams.t !== 'ready' || viewer.t !== 'signed-in')
      return { t: 'workspace' };
    const name = joinedTeamName(teams.value, viewer.viewer.id);
    return name ? { t: 'team', name } : { t: 'workspace' };
  };
  const welcomeAwaitsTeams = () =>
    storyStep() === 'welcome' && teamDirectory.teams().t === 'loading';
  const onSomeoneElsesTeam = (viewerId: string) => {
    const teams = teamDirectory.teams();
    return (
      teams.t === 'ready' && joinedTeamName(teams.value, viewerId) !== undefined
    );
  };
  const licensed = () => {
    const viewer = context.viewer();
    return viewer.t === 'signed-in' && viewer.viewer.licensed;
  };
  // The plan is settled before the routines step, but onboarding completes
  // after it; a reload there falls back to what the license says.
  const [finishPlan, setFinishPlan] = createSignal<() => Promise<void>>();
  // With suggestions off there is no routines step: the plan finishes.
  const choosePlan = (finishWith: () => Promise<void>) => {
    if (finish.finishing()) return;
    if (!context.routineSuggestionsEnabled()) {
      fireAndForget(finishWith(), 'onboarding');
      return;
    }
    setFinishPlan(() => finishWith);
    flow.leave('completed');
    goTo('routines');
  };
  const finishOnboarding = () => {
    const finishWith =
      finishPlan() ??
      (licensed() ? () => finish.finishPremium() : () => finish.finishFree());
    return finishWith();
  };
  const advance = (outcome: StepOutcome = 'completed') => {
    if (finish.finishing()) return;
    const next = flow.leave(outcome);
    const skipsTeam = passesTeam(next);
    if (skipsTeam)
      context.track('onboarding_v4_team', { action: 'already_on_team' });
    const viewer = context.viewer();
    if ((step() === 'team' || skipsTeam) && viewer.t === 'signed-in') {
      if (viewer.viewer.licensed) {
        choosePlan(() => finish.finishPremium());
        return;
      }
      // Only a team's owner buys a plan, for the whole team: a member of
      // someone else's free team starts on Free, with no plan to choose.
      if (onSomeoneElsesTeam(viewer.viewer.id)) {
        choosePlan(() => finish.finishFree());
        return;
      }
    }
    goTo(skipsTeam ? 'plan' : next);
  };
  // A resumed plan step (a saved step, or a `?step=plan` link) never passes
  // through advance(), so a member of someone else's team finishes on Free
  // here too, once the team list says so; the plan offer waits for it.
  const planAwaitsTeams = () =>
    step() === 'plan' && !licensed() && teamDirectory.teams().t === 'loading';
  const memberOnPlanStep = () => {
    const viewer = context.viewer();
    return (
      step() === 'plan' &&
      viewer.t === 'signed-in' &&
      !viewer.viewer.licensed &&
      onSomeoneElsesTeam(viewer.viewer.id)
    );
  };
  createEffect(() => {
    if (!memberOnPlanStep()) return;
    untrack(() => choosePlan(() => finish.finishFree()));
  });
  const viewerEmail = () => {
    const viewer = context.viewer();
    return viewer.t === 'signed-in' ? viewer.viewer.email : undefined;
  };
  const showPlanOffer = () => {
    const viewer = context.viewer();
    return (
      step() === 'plan' &&
      props.checkoutReturn?.t !== 'success' &&
      viewer.t === 'signed-in' &&
      !viewer.viewer.licensed &&
      !planAwaitsTeams() &&
      !memberOnPlanStep()
    );
  };
  const back = () => {
    const current = step();
    // The plan is settled (and maybe paid for) once routines show.
    if (current === 'routines') return undefined;
    const previous = current && previousOnboardingStep(current);
    const target = passesTeam(previous) ? 'tools' : previous;
    return target && !finish.finishing() ? () => goTo(target) : undefined;
  };

  return (
    <OnboardingShell
      wide
      onBack={back()}
      overlay={
        <Show
          when={(LOCAL_ONLY || canBypassOnboarding(viewerEmail())) && step()}
        >
          {(current) => (
            <BypassButton
              disabled={finish.finishing()}
              onBypass={() =>
                fireAndForget(finish.bypass(current()), 'onboarding')
              }
            />
          )}
        </Show>
      }
      explainerLabel={showPlanOffer() ? 'See more' : undefined}
      explainer={
        showPlanOffer() ? (
          <PlanComparisonView
            disabled={finish.finishing()}
            onContinueFree={() => choosePlan(() => finish.finishFree())}
            onBackToPro={() => focusStepHeading(content, true)}
            onStartPlan={(plan, interval) =>
              fireAndForget(
                finish.startPremiumCheckout(plan, 'standard', interval),
                'onboarding'
              )
            }
          />
        ) : step() === 'security' ||
          step() === 'work' ||
          step() === 'personal' ? (
          <OnboardingTrustDetails
            topic={step() === 'security' ? 'security' : 'google'}
            microsoft={step() === 'work' && outlookAvailable()}
            imap={step() === 'work' && !!suggestedImapAddress()}
          />
        ) : undefined
      }
    >
      <div ref={content} class="flex flex-col gap-8">
        <Switch fallback={<StepFallback />}>
          <Match
            when={
              welcomeAwaitsTeams() || planAwaitsTeams() || memberOnPlanStep()
            }
          >
            <StepFallback />
          </Match>
          <Match when={storyStep()}>
            {(story) => (
              <StoryStageView
                step={story()}
                welcome={welcome()}
                onNext={() => advance()}
                onWorkspaceContinue={(color) => {
                  const viewer = context.viewer();
                  if (viewer.t !== 'signed-in') return;
                  context.applyAccent(color, viewer.viewer.id);
                  advance();
                }}
              >
                <ToolsStep onContinue={() => advance()} />
              </StoryStageView>
            )}
          </Match>
          <Match when={step() === 'work' || step() === 'personal'}>
            <EmailStep
              mode={step() === 'personal' ? 'personal' : 'work'}
              signupProvider={
                step() === 'work' ? flow.signupProvider() : undefined
              }
              onSignupChained={flow.consumeSignupProvider}
              onContinue={() => advance()}
              onSkip={() => advance('skipped')}
            />
          </Match>
          <Match when={step() === 'team'}>
            <TeamStep
              finishing={finish.finishing()}
              onContinue={() => advance()}
              onSkip={() => advance('skipped')}
            />
          </Match>
          <Match when={step() === 'plan'}>
            <PlanStep
              checkoutReturn={props.checkoutReturn}
              finishing={finish.finishing()}
              onStartCheckout={(tier, terms) =>
                fireAndForget(
                  finish.startPremiumCheckout(tier, terms),
                  'onboarding'
                )
              }
              onContinueFree={() => choosePlan(() => finish.finishFree())}
              renderInviteOffer={props.renderInviteOffer}
              onPremiumPaid={async (tier) =>
                choosePlan(() => finish.finishPremium(tier))
              }
            />
          </Match>
          <Match when={step() === 'routines'}>
            <RoutinesStep
              finishing={finish.finishing()}
              onFinish={() => fireAndForget(finishOnboarding(), 'onboarding')}
            />
          </Match>
        </Switch>
      </div>
    </OnboardingShell>
  );
}
