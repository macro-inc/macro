/**
 * The respond route (RFC 02 §4): `/app/form/:id/respond`. One page, two
 * shells: signed-in visitors see it inside the app shell (sidebar, command
 * menu) and can edit their response; anonymous
 * visitors get the focused shell, so a public form never meets the login
 * redirect (`withFormRespondShell` in `routes/shells.tsx`). The form itself is the shared
 * `RespondView`.
 */
import { TraceFlow, usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import Eye from '@icon/system/regular/eye.svg';
import { Telemetry } from '@macro-inc/observability';
import { useNavigate, useSearchParams } from '@solidjs/router';
import { Button, Layer } from '@ui';
import { createSignal, onCleanup, Show } from 'solid-js';
import { FormProvider } from './context/form-context';
import {
  DEMO_BOOKING_TARGET,
  DEMO_FORM_ID,
  DEMO_WORK_EMAIL_QUESTION_ID,
  demoAnswerProblem,
  demoBookingGuest,
  qualifiesForDemo,
} from './core/demo-request';
import { createAppFormContext } from './form-context-production';
import { SignInToRespond } from './sign-in-to-respond';
import { FormLoadFailureView, FormSkeleton } from './views/form-page-view';
import { RespondView } from './views/respond-view';

function RespondFooter() {
  return (
    <footer class="mx-auto flex w-full max-w-[680px] flex-col gap-1 px-4 pb-8 text-center text-[11px] text-ink-muted">
      <p>Never submit passwords through Macro Forms.</p>
      <p>
        <a
          href="mailto:abuse@macro.com?subject=Report%20a%20form"
          class="hover:underline"
        >
          Report this form
        </a>
      </p>
    </footer>
  );
}

function FormRespondContent(props: { formId: string }) {
  const navigate = useNavigate();
  const userId = useUserId();
  const [searchParams] = useSearchParams();
  const preview = () => searchParams.preview === 'true';
  const demo = props.formId === DEMO_FORM_ID;
  const embedded =
    demo && Boolean(document.documentElement.dataset.siteColorScheme);
  const [bookingOffer, setBookingOffer] = createSignal<{
    target: typeof DEMO_BOOKING_TARGET;
    guest: NonNullable<ReturnType<typeof demoBookingGuest>>;
  }>();
  const context = createAppFormContext({
    openRelated: (destination) =>
      navigate(`/database/${destination.databaseId}`),
    openChannel: (channelId) => navigate(`/channel/${channelId}`),
    openCalendarSettings: () => navigate('/scheduling'),
  });
  if (embedded) {
    const openReceipt = context.booking.openReceipt;
    context.booking.openReceipt = (receipt) => {
      window.parent.postMessage(
        { type: 'macro:booking-made' },
        window.location.origin
      );
      openReceipt(receipt);
    };
  }
  if (demo) {
    let submission = 0;
    onCleanup(() => {
      submission++;
    });
    const submit = context.responses.submit;
    context.responses.submit = (id, answers) => {
      if (id !== DEMO_FORM_ID) return submit(id, answers);
      const current = ++submission;
      setBookingOffer(undefined);
      const trace = Telemetry.captureContext();
      return submit(id, answers).map(async (outcome) => {
        if (
          current !== submission ||
          preview() ||
          outcome.kind !== 'submitted' ||
          outcome.booking
        ) {
          return outcome;
        }
        const details = demoBookingGuest(answers);
        if (!details) return outcome;

        // Save every request first so a visitor can still get follow-up if they cannot book.
        const eligible = await trace.run(() =>
          Telemetry.span('form.demo.eligibility', async (span) => {
            span.setAttr('form.id', id);
            return qualifiesForDemo(answers);
          })
        );
        if (eligible && current === submission && !preview()) {
          setBookingOffer({ target: DEMO_BOOKING_TARGET, guest: details });
        }
        return outcome;
      });
    };
  }
  const source = context.createFormSource(() => props.formId);
  usePending('form.detail', () => !source.detail() && !source.failure());
  return (
    <FormProvider value={context}>
      <Layer depth={1}>
        <main class="h-full min-h-0 overflow-y-auto bg-canvas-base text-ink touch:pt-(--safe-top) touch:pb-(--mobile-content-inset-bottom)">
          <Show
            when={source.detail()}
            fallback={
              <Show when={source.failure()} fallback={<FormSkeleton />}>
                {(failure) => (
                  <div class="mx-auto flex max-w-[680px] flex-col px-4 py-16">
                    <FormLoadFailureView
                      failure={failure()}
                      onRetry={() =>
                        fireAndForget(source.refetch(), 'form-respond')
                      }
                    />
                    <Show when={failure().kind === 'sign-in'}>
                      <SignInToRespond class="mx-auto text-sm text-link hover:underline">
                        Sign in
                      </SignInToRespond>
                    </Show>
                  </div>
                )}
              </Show>
            }
          >
            {(detail) => (
              <Show
                when={!preview() || detail().access !== 'view'}
                fallback={
                  <div class="mx-auto max-w-[680px] px-4 py-16">
                    <FormLoadFailureView
                      failure={{ kind: 'forbidden' }}
                      onRetry={() =>
                        fireAndForget(source.refetch(), 'form-respond')
                      }
                    />
                  </div>
                }
              >
                {/* A preview answers nothing for real: switching to or from it
                  in this mounted route starts the form again. */}
                <Show
                  when={preview()}
                  fallback={
                    <RespondView
                      detail={detail()}
                      refetch={source.refetch}
                      compact={false}
                      bookingOffer={bookingOffer()}
                      validateAnswer={demo ? demoAnswerProblem : undefined}
                      emailQuestionId={
                        demo ? DEMO_WORK_EMAIL_QUESTION_ID : undefined
                      }
                    />
                  }
                >
                  <RespondView
                    detail={detail()}
                    refetch={source.refetch}
                    compact={false}
                    preview
                    header={
                      <header class="flex flex-wrap items-center justify-between gap-2 text-sm text-ink-muted">
                        <span class="flex items-center gap-2">
                          <Eye class="size-4" />
                          Preview · responses won’t be saved
                        </span>
                        <Button
                          variant="secondary"
                          onClick={() =>
                            navigate(
                              `/form/${encodeURIComponent(props.formId)}`
                            )
                          }
                        >
                          Back to builder
                        </Button>
                      </header>
                    }
                  />
                </Show>
                <Show
                  when={
                    !bookingOffer() &&
                    !preview() &&
                    detail().form.audience === 'public'
                  }
                >
                  <Show when={!userId() && !embedded}>
                    <p class="mx-auto mb-6 max-w-3xl px-6 text-center text-xs text-ink-muted">
                      You’re responding anonymously.{' '}
                      <SignInToRespond>Sign in</SignInToRespond> to edit your
                      answer later.
                    </p>
                  </Show>
                  <RespondFooter />
                </Show>
              </Show>
            )}
          </Show>
        </main>
      </Layer>
    </FormProvider>
  );
}

/**
 * Not behind the forms flag: the flag gates authoring, and a public form
 * must open for visitors outside the rollout. The service answers who may
 * respond.
 */
export function FormRespondPage(props: { formId: string }) {
  const [searchParams] = useSearchParams();
  return (
    <TraceFlow
      name="view.form-respond"
      key={() => `${props.formId}:${searchParams.preview === 'true'}`}
      attributes={{
        'form.id': props.formId,
        'form.preview': searchParams.preview === 'true',
      }}
    >
      <Show when={props.formId} keyed>
        {(formId) => <FormRespondContent formId={formId} />}
      </Show>
    </TraceFlow>
  );
}
