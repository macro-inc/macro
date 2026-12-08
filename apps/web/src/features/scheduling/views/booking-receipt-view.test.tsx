import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, onTestFinished, vi } from 'vitest';
import { useCalendarPreferences } from '../../calendar/utils/preferences';
import { getDefaultCalendarTimeFormat } from '../../calendar/utils/time-format';
import type { ChangeStatus } from '../core/booking-change';
import type { Booking, BookingReceipt } from '../core/types';
import { BookingReceiptView } from './booking-receipt-view';

afterEach(cleanup);

function receipt(overrides: Partial<Booking> = {}): BookingReceipt {
  return {
    token: 'token',
    scheduleTimeZone: 'UTC',
    booking: {
      id: 'meeting',
      eventTypeId: 'intro',
      title: 'Introduction',
      name: 'Alex Morgan',
      email: 'alex@example.com',
      startsAt: '2026-09-18T17:00:00Z',
      endsAt: '2026-09-18T17:30:00Z',
      timeZone: 'UTC',
      hosts: ['host'],
      status: 'failed',
      abandonedAt: '2026-09-18T15:00:00Z',
      location: '',
      answers: {},
      attendance: 'unknown',
      rescheduleCount: 0,
      rescheduledAt: null,
      ...overrides,
    },
  };
}

function renderReceipt(afterCancel: BookingReceipt, returned?: Booking) {
  const [current, setCurrent] = createSignal(receipt());
  const cancel = vi.fn(async () => {
    setCurrent(afterCancel);
    return returned ?? afterCancel.booking;
  });
  render(() => (
    <BookingReceiptView
      receipt={current()}
      onRetry={() => {}}
      cancel={cancel}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
  return cancel;
}

async function confirmCancel() {
  const user = userEvent.setup();
  await user.click(screen.getByRole('button', { name: 'Cancel booking' }));
  await user.click(
    screen.getByRole('button', { name: 'Confirm cancellation' })
  );
}

it('offers only Cancel on a booking Macro stopped retrying', async () => {
  const cancel = renderReceipt(receipt({ status: 'cancelled' }));
  expect(
    screen.getByRole('heading', { name: 'Not added to your host’s calendar' })
  ).toBeTruthy();
  expect(screen.queryByText(/retrying/)).toBeNull();
  expect(screen.queryByRole('button', { name: 'Reschedule' })).toBeNull();
  expect(
    screen.getByText('Keep this private link to cancel your booking.')
  ).toBeTruthy();
  await confirmCancel();
  expect(cancel).toHaveBeenCalledOnce();
  expect(
    screen.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeTruthy();
  expect(screen.queryByRole('alert')).toBeNull();
});

it('says so when the host’s calendar refuses the cancellation', async () => {
  renderReceipt(receipt());
  await confirmCancel();
  expect(screen.getByRole('alert').textContent).toBe(
    'The cancellation didn’t reach your host’s calendar. Please try again later.'
  );
});

it('drops the refusal once the receipt shows the booking cancelled', async () => {
  renderReceipt(receipt({ status: 'cancelled' }), receipt().booking);
  await confirmCancel();
  expect(
    screen.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeTruthy();
  expect(screen.queryByRole('alert')).toBeNull();
});

it('keeps the visitor’s own clock whatever the calendar is set to', () => {
  const [, setPreferences] = useCalendarPreferences();
  // The calendar set to the other clock than the runner's locale, so the
  // receipt following it would read differently.
  setPreferences(
    'timeFormat',
    getDefaultCalendarTimeFormat() === '24-hour' ? '12-hour' : '24-hour'
  );
  onTestFinished(() => setPreferences('timeFormat', '12-hour'));
  renderReceipt(receipt());
  const visitorClock = new Date('2026-09-18T17:00:00Z').toLocaleString([], {
    dateStyle: 'full',
    timeStyle: 'short',
    timeZone: 'UTC',
  });
  expect(screen.getByText(visitorClock)).toBeTruthy();
});

it('says a processing booking updates by itself, and a cancelled one does not', () => {
  const [current, setCurrent] = createSignal(
    receipt({ status: 'processing', abandonedAt: null })
  );
  render(() => (
    <BookingReceiptView
      receipt={current()}
      onRetry={() => {}}
      cancel={vi.fn()}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
  expect(
    screen.getByRole('heading', { name: 'Updating your booking' })
  ).toBeTruthy();
  expect(screen.getByText(/this page updates by itself/)).toBeTruthy();

  setCurrent(receipt({ status: 'cancelled', abandonedAt: null }));
  expect(
    screen.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeTruthy();
  expect(screen.queryByText(/this page updates by itself/)).toBeNull();
});

it('offers Try again when the booking could not be loaded', async () => {
  const onRetry = vi.fn();
  render(() => (
    <BookingReceiptView
      failure="unreachable"
      onRetry={onRetry}
      cancel={vi.fn()}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
  expect(screen.getByText(/We could not load this booking/)).toBeTruthy();
  await userEvent
    .setup()
    .click(screen.getByRole('button', { name: 'Try again' }));
  expect(onRetry).toHaveBeenCalledOnce();
});

it('drops the reschedule-or-cancel line once the booking is cancelled', async () => {
  const [current, setCurrent] = createSignal(
    receipt({ status: 'confirmed', abandonedAt: null })
  );
  render(() => (
    <BookingReceiptView
      receipt={current()}
      onRetry={() => {}}
      cancel={vi.fn()}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
  expect(
    screen.getByText(
      'Keep this private link to reschedule or cancel your booking.'
    )
  ).toBeTruthy();

  setCurrent(receipt({ status: 'cancelled', abandonedAt: null }));
  expect(
    screen.getByRole('heading', { name: 'Booking cancelled' })
  ).toBeTruthy();
  expect(screen.queryByText(/Keep this private link/)).toBeNull();
});

function renderChange(booking: BookingReceipt, change: ChangeStatus) {
  render(() => (
    <BookingReceiptView
      receipt={booking}
      onRetry={() => {}}
      change={change}
      cancel={vi.fn()}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
}

it('says a cancellation whose answer was lost is still going through', () => {
  renderChange(receipt({ status: 'processing', abandonedAt: null }), {
    kind: 'cancel',
    progress: 'in-flight',
  });
  expect(
    screen.getByRole('heading', { name: 'Cancelling your booking' })
  ).toBeTruthy();
  expect(screen.getByText(/this page updates by itself/)).toBeTruthy();
  expect(screen.queryByText(/Your time is reserved/)).toBeNull();
  expect(screen.queryByText(/Keep this private link/)).toBeNull();
  expect(screen.queryByRole('alert')).toBeNull();
  expect(screen.queryByRole('button', { name: 'Cancel booking' })).toBeNull();
});

it('keeps saying so while the booking it read back predates the cancellation', () => {
  renderChange(receipt({ status: 'confirmed', abandonedAt: null }), {
    kind: 'cancel',
    progress: 'in-flight',
  });
  expect(
    screen.getByRole('heading', { name: 'Cancelling your booking' })
  ).toBeTruthy();
  expect(screen.queryByText(/calendar invitation has been sent/)).toBeNull();
  expect(screen.queryByRole('button', { name: 'Reschedule' })).toBeNull();
});

it('says a cancellation whose answer was lost never reached the booking', () => {
  renderChange(receipt({ status: 'confirmed', abandonedAt: null }), {
    kind: 'cancel',
    progress: 'not-applied',
  });
  expect(screen.getByRole('heading', { name: 'You’re booked' })).toBeTruthy();
  expect(screen.getByRole('alert').textContent).toBe(
    'Cancellation failed. Your booking has not been marked cancelled. Please try again.'
  );
  expect(screen.getByRole('button', { name: 'Cancel booking' })).toBeTruthy();
});

it('follows a move whose answer was lost until it settles', () => {
  const [change, setChange] = createSignal<ChangeStatus>({
    kind: 'move',
    progress: 'in-flight',
  });
  render(() => (
    <BookingReceiptView
      receipt={receipt({ status: 'processing', abandonedAt: null })}
      onRetry={() => {}}
      change={change()}
      cancel={vi.fn()}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
  expect(
    screen.getByRole('heading', { name: 'Moving your booking' })
  ).toBeTruthy();
  setChange({ kind: 'move', progress: 'not-applied' });
  expect(screen.getByRole('alert').textContent).toBe(
    'Rescheduling failed. Your booking stays at its original time. Please try again.'
  );
});

it('says a link that names no booking is not valid, without Try again', () => {
  render(() => (
    <BookingReceiptView
      failure="invalid-link"
      onRetry={() => {}}
      cancel={vi.fn()}
      loadSlots={async () => []}
      reschedule={async () => {}}
    />
  ));
  expect(
    screen.getByText(
      'This booking link isn’t valid. Open it again from your calendar invitation.'
    )
  ).toBeTruthy();
  expect(screen.queryByText(/We could not load this booking/)).toBeNull();
  expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
});
