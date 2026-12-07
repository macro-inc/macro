import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { useLocation, useNavigate } from '@solidjs/router';
import { Show, Suspense } from 'solid-js';
import { BookingPageSkeleton } from './booking-page-skeleton';
import { BookingPageFallback } from './components/booking-page-fallback';
import {
  createBookingReceiptSource,
  createPublicBookingSource,
  createPublicProfileSource,
} from './queries/public';
import { BookingReceiptView } from './views/booking-receipt-view';
import { PublicBookingView } from './views/public-booking-view';

type BookingPageParams = { profile: string; slug?: string };

// The website opens these pages in its booking dialog. No other site can frame
// them: the booking paths allow same-origin framing only.
const isEmbedded = () => window.parent !== window;

/** Tells the page around a framed booking page that a booking was made. */
const BOOKING_MADE = 'macro:booking-made';

function BookingPageContent(params: BookingPageParams) {
  const navigate = useNavigate();
  const profile = createPublicProfileSource(() => params.profile);
  const source = createPublicBookingSource();
  return (
    <Show
      when={profile.profile()}
      fallback={
        <BookingPageFallback
          failure={profile.failure()}
          onRetry={() => fireAndForget(profile.retry(), 'scheduling')}
        />
      }
    >
      {(p) => (
        <Show
          when={
            !params.slug || p().eventTypes.some((e) => e.slug === params.slug)
          }
          fallback={
            <p class="p-12 text-center">{t('bookingPage.eventClosed')}</p>
          }
        >
          <PublicBookingView
            profile={p()}
            event={p().eventTypes.find((e) => e.slug === params.slug)}
            source={source}
            embedded={isEmbedded()}
            onEvent={(slug) => navigate(`/book/${params.profile}/${slug}`)}
            onReceipt={(r) => {
              // The website records the booking in its own analytics; it
              // cannot see into the frame.
              if (isEmbedded())
                window.parent.postMessage(
                  { type: BOOKING_MADE },
                  window.location.origin
                );
              navigate(`/booking/${r.booking.id}#${r.token}`);
            }}
          />
        </Show>
      )}
    </Show>
  );
}
export function PublicBookingPage(props: BookingPageParams) {
  return (
    <Suspense fallback={<BookingPageSkeleton />}>
      <BookingPageContent profile={props.profile} slug={props.slug} />
    </Suspense>
  );
}

function ReceiptContent(params: { id: string }) {
  const location = useLocation();
  const token = () => location.hash.slice(1);
  const source = createBookingReceiptSource(() => params.id, token);
  return (
    <BookingReceiptView
      receipt={source.receipt.isPending ? undefined : source.receipt.data}
      failure={source.failure()}
      onRetry={() => fireAndForget(source.receipt.refetch(), 'scheduling')}
      change={source.change()}
      cancel={source.cancel}
      loadSlots={source.replacementSlots}
      reschedule={source.reschedule}
      embedded={isEmbedded()}
    />
  );
}

export function BookingReceiptPage(props: { id: string }) {
  return (
    <Suspense fallback={<BookingPageSkeleton />}>
      <ReceiptContent id={props.id} />
    </Suspense>
  );
}
