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
import { useNavigate, useSearchParams } from '@solidjs/router';
import { Button, Layer } from '@ui';
import { createSignal, onCleanup, Show } from 'solid-js';
import { RespondFooter } from './components/respond/respond-footer';
import { FormProvider } from './context/form-context';
import {
  DEMO_BOOKING_TARGET,
  DEMO_EVENT_PATH,
  DEMO_FORM_ID,
  demoBookingGuest,
  qualifiesForDemo,
} from './core/demo-request';
import { createAppFormContext } from './form-context-production';
import { SignInToRespond } from './sign-in-to-respond';
import { BookingStepView } from './views/booking-step-view';
import { FormLoadFailureView, FormSkeleton } from './views/form-page-view';
import { RespondView } from './views/respond-view';
import './demo-request-embed.css';

function FormRespondContent(props: { formId: string }) {
  const embeddedDemo = () =>
    props.formId === DEMO_FORM_ID && window.self !== window.top;
  const navigate = useNavigate();
  const userId = useUserId();
  const [searchParams] = useSearchParams();
  const preview = () => searchParams.preview === 'true';
  const [guest, setGuest] = createSignal<ReturnType<typeof demoBookingGuest>>();
  const context = createAppFormContext({
    openRelated: (destination) =>
      navigate(`/database/${destination.databaseId}`),
    openChannel: (channelId) => navigate(`/channel/${channelId}`),
    openCalendarSettings: () => navigate('/scheduling'),
  });
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });
  const save = context.responses.submit;
  context.responses.submit = (id, answers) => {
    const result = save(id, answers);
    if (id !== DEMO_FORM_ID) return result;
    // Keep every successful request in the response table before offering a time.
    return result.map(async (outcome) => {
      if (
        outcome.kind === 'submitted' &&
        !outcome.booking &&
        (await qualifiesForDemo(answers))
      ) {
        if (mounted && props.formId === id) {
          const details = demoBookingGuest(answers, outcome.rowId);
          if (details) setGuest(details);
          else window.location.assign(DEMO_EVENT_PATH);
        }
      }
      return outcome;
    });
  };
  const source = context.createFormSource(() => props.formId);
  usePending('form.detail', () => !source.detail() && !source.failure());
  return (
    <FormProvider value={context}>
      <Layer depth={1}>
        <Show
          when={props.formId === DEMO_FORM_ID && !preview() && guest()}
          fallback={
            <main
              classList={{ 'demo-request-respond': embeddedDemo() }}
              class="h-full min-h-0 overflow-y-auto bg-canvas-base text-ink touch:pt-(--safe-top) touch:pb-(--mobile-content-inset-bottom)"
            >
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
                      when={!preview() && detail().form.audience === 'public'}
                    >
                      <Show when={!userId() && !embeddedDemo()}>
                        <p class="mx-auto mb-6 max-w-3xl px-6 text-center text-xs text-ink-muted">
                          You’re responding anonymously.{' '}
                          <SignInToRespond>Sign in</SignInToRespond> to edit
                          your answer later.
                        </p>
                      </Show>
                      <RespondFooter />
                    </Show>
                  </Show>
                )}
              </Show>
            </main>
          }
        >
          {(guest) => (
            <main class="h-full overflow-y-auto bg-canvas-base p-4 text-ink">
              <TraceFlow
                name="form.booking"
                attributes={{
                  'form.id': DEMO_FORM_ID,
                  'booking.event_id': DEMO_BOOKING_TARGET.eventTypeId,
                }}
              >
                <BookingStepView
                  booking={{
                    title: 'Book a time',
                    description: '',
                    target: DEMO_BOOKING_TARGET,
                  }}
                  guest={guest()}
                  preview={false}
                  onReceipt={(receipt) => {
                    if (embeddedDemo()) {
                      window.parent.postMessage(
                        { type: 'macro:booking-made' },
                        window.location.origin
                      );
                    }
                    context.booking.openReceipt(receipt);
                  }}
                />
              </TraceFlow>
            </main>
          )}
        </Show>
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
