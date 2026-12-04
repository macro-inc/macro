import '@fontsource-variable/inter';
import '../../../index.css';
import {
  BookingRejectedError,
  TimeTakenError,
} from '@app/features/scheduling/core/booking-error';
import type { BookingRequest } from '@app/features/scheduling/core/types';
import { interfaceLanguageReady } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { FormProvider } from '../context/form-context';
import type { FormDetail, FormSection } from '../core/form-model';
import { createMockFormContext } from '../tests/mock-context';
import { RespondView } from '../views/respond-view';

const INTRO_CALL = { profileId: 'profile-1', eventTypeId: 'intro-call' };

const EVENTS = {
  'intro-call': {
    profile: {
      id: 'profile-1',
      name: 'Ada Lovelace',
      description: '',
      eventTypes: [],
    },
    event: {
      id: 'intro-call',
      title: 'Intro call',
      slug: 'intro',
      description: 'A short hello.',
      durationMinutes: 30,
      location: '',
      macroCall: false,
      googleMeet: true,
      questions: [],
      requiresConfirmation: false,
      mode: 'individual' as const,
    },
  },
};

const BOOKING_STEP: FormSection = {
  id: 'call',
  title: 'Book a call',
  description: 'Thirty minutes with the team.',
  kind: 'booking',
  gateRules: null,
  gateMessage: '',
  showWhen: null,
  bookingTarget: INTRO_CALL,
  questions: [],
};

/** `?form=plain`: no booking step, so Submit ends on Preview complete. */
const PLAIN = new URLSearchParams(location.search).get('form') === 'plain';
/**
 * `?form=live`: a respondent's form, whose host refuses every booking.
 * `?form=taken`: the same, but someone else takes the first time sent first.
 */
const TAKEN = new URLSearchParams(location.search).get('form') === 'taken';
const LIVE =
  TAKEN || new URLSearchParams(location.search).get('form') === 'live';

function detail(): FormDetail {
  return {
    form: {
      id: 'form-1',
      name: 'Team intro',
      description: 'Tell us who you are.',
      ownerId: 'macro|owner@example.com',
      databaseId: 'database-1',
      tableId: 'table-1',
      audience: 'members',
      status: 'open',
      closesAt: null,
      tallyVisible: false,
      responsesVisible: false,
      anonymous: false,
      confirmationMessage: '',
      branding: { logoFileId: null, coverFileId: null, accentColor: null },
      submittedColumnId: null,
      respondentColumnId: null,
    },
    layout: {
      sections: [
        {
          id: 'about',
          title: 'About you',
          description: '',
          kind: 'questions',
          gateRules: null,
          gateMessage: '',
          showWhen: null,
          bookingTarget: null,
          questions: [
            {
              id: 'q-name',
              columnId: 'name',
              helpText: '',
              required: true,
              widget: 'short',
            },
          ],
        },
        ...(PLAIN ? [] : [BOOKING_STEP]),
      ],
    },
    columns: [
      { id: 'name', name: 'Name', kind: { type: 'text' }, options: [] },
    ],
    access: 'edit',
    tableGone: false,
  };
}

/** Two afternoon times on the day asked for, in UTC. */
function sampleSlots(date: string) {
  return [14, 15].map((hour) => ({
    startsAt: `${date}T${hour}:00:00.000Z`,
    endsAt: `${date}T${hour}:30:00.000Z`,
  }));
}

function Fixture() {
  const [timesFailures, setTimesFailures] = createSignal(0);
  const [taken, setTaken] = createSignal<string[]>([]);
  let scroller: HTMLDivElement | undefined;
  const { context } = createMockFormContext({
    detail: detail(),
    booking: { events: EVENTS },
    submitOutcome: {
      kind: 'submitted',
      responseId: 'response-1',
      booking: LIVE
        ? {
            sectionId: BOOKING_STEP.id,
            title: BOOKING_STEP.title,
            description: BOOKING_STEP.description,
            target: INTRO_CALL,
          }
        : null,
    },
  });
  const withSource = {
    ...context,
    booking: {
      ...context.booking,
      createSource: () => ({
        slots: async (_profile: string, _event: string, date: string) => {
          if (timesFailures() > 0) {
            setTimesFailures((n) => n - 1);
            throw new TypeError('Failed to fetch');
          }
          return sampleSlots(date).filter(
            (slot) => !taken().includes(slot.startsAt)
          );
        },
        book: async (
          _profile: string,
          _event: string,
          request: BookingRequest
        ) => {
          if (TAKEN && !taken().length) {
            setTaken([request.startsAt]);
            throw new TimeTakenError();
          }
          throw LIVE
            ? new BookingRejectedError()
            : new Error('Preview books nothing');
        },
      }),
    },
  };
  return (
    // The app's styles fix the document's height, so the fixture scrolls itself.
    <div ref={scroller} class="h-screen overflow-y-auto bg-surface-0 text-ink">
      <div class="flex gap-2 p-2">
        <button
          type="button"
          class="rounded border border-edge px-2 py-1 text-xs"
          onClick={() => setTimesFailures((n) => n + 1)}
        >
          {timesFailures() > 0
            ? `Failing ${timesFailures()} times reads`
            : 'Fail loading times'}
        </button>
      </div>
      <div class="mx-auto w-full max-w-3xl p-4">
        <FormProvider value={withSource}>
          <RespondView
            detail={detail()}
            compact={false}
            preview={!LIVE}
            scrollContainer={() => scroller}
            refetch={async () => true}
          />
        </FormProvider>
      </div>
    </div>
  );
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const root = document.getElementById('root');
// Like the app's boot, paint once the browser language's messages are in.
await interfaceLanguageReady(1000);
if (root) render(() => <Fixture />, root);
