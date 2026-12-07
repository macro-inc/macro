/**
 * @vitest-environment jsdom
 */

import { FakeToaster } from '@core/component/Toast/tests/fake-toast';
import type { TimeZoneSettings } from '@service-calendar/generated/schemas/timeZoneSettings';
import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import {
  afterAll,
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';

const mocks = vi.hoisted(() => ({ mutate: vi.fn() }));

const [settings, setSettings] = createSignal<TimeZoneSettings | undefined>();

// The fake toaster draws actions only; a close is the person's dismissal.
vi.mock('@core/component/Toast/Toast', async () => {
  const fake = await import('@core/component/Toast/tests/fake-toast');
  return {
    ...fake,
    toast: {
      ...fake.toast,
      custom: (
        config: Parameters<typeof fake.toast.custom>[0],
        options?: { onDismiss?: () => void }
      ) => {
        let id: number;
        id = fake.toast.custom({
          ...config,
          actions: [
            ...(config.actions ?? []),
            {
              label: config.dismissLabel ?? 'Dismiss',
              onClick: () => {
                fake.toast.dismiss(id);
                options?.onDismiss?.();
              },
            },
          ],
        });
        return id;
      },
    },
  };
});

vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));

vi.mock('@core/context/user', () => ({ useUserId: () => () => 'macro|self' }));

vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarTimeZoneSettingFlagState: () => () => ({
    enabled: true,
    loading: false,
  }),
}));

vi.mock('@queries/calendar/time-zone', () => ({
  useCalendarTimeZoneQuery: () => ({
    get isPending() {
      return settings() === undefined;
    },
    isError: false,
    get data() {
      return settings();
    },
    refetch: vi.fn(),
  }),
  useSetCalendarTimeZoneMutation: () => ({ mutate: mocks.mutate }),
}));

import { CalendarTimeZonePrompt } from './time-zone-prompt';

const PERSIST_KEY = 'macro:calendar-time-zone-prompt:dismissed';
const systemTimeZone = process.env.TZ;

const stored = (timeZone: string, askToUpdate = true): TimeZoneSettings => ({
  timeZone: { timeZone, source: 'setting' },
  askToUpdate,
});

function renderPrompt() {
  render(() => (
    <>
      <FakeToaster />
      <CalendarTimeZonePrompt />
    </>
  ));
}

beforeEach(() => {
  localStorage.clear();
  process.env.TZ = 'Europe/London';
  setSettings(undefined);
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

afterAll(() => {
  process.env.TZ = systemTimeZone;
});

describe('CalendarTimeZonePrompt', () => {
  it('offers the device’s zone while the device is somewhere else', async () => {
    const user = userEvent.setup();
    setSettings(stored('America/New_York'));
    renderPrompt();

    expect(
      screen.getByText(
        'This device is on London time. Your agents, routines and new events use New York time.'
      )
    ).toBeTruthy();

    await user.click(screen.getByRole('button', { name: 'Use London time' }));
    expect(mocks.mutate).toHaveBeenCalledWith(
      { userId: 'macro|self', timeZone: 'Europe/London' },
      expect.anything()
    );
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('stays quiet in the person’s own zone and once they turned it off', () => {
    setSettings(stored('Europe/London'));
    renderPrompt();
    expect(screen.queryByRole('status')).toBeNull();
    cleanup();

    setSettings(stored('America/New_York', false));
    renderPrompt();
    expect(screen.queryByRole('status')).toBeNull();
    expect(mocks.mutate).not.toHaveBeenCalled();
  });

  it('fills an unknown zone from the device once, without asking', () => {
    setSettings({ timeZone: null, askToUpdate: true });
    renderPrompt();

    expect(screen.queryByRole('status')).toBeNull();
    expect(mocks.mutate).toHaveBeenCalledTimes(1);
    expect(mocks.mutate).toHaveBeenCalledWith(
      { userId: 'macro|self', timeZone: 'Europe/London' },
      expect.anything()
    );

    // A refused write puts the unknown zone back; the page does not retry.
    setSettings({ timeZone: null, askToUpdate: true });
    expect(mocks.mutate).toHaveBeenCalledTimes(1);
  });

  it('Not now holds for that zone across reloads, and a new zone asks again', async () => {
    const user = userEvent.setup();
    setSettings(stored('America/New_York'));
    renderPrompt();

    await user.click(screen.getByRole('button', { name: 'Not now' }));
    expect(screen.queryByRole('status')).toBeNull();
    expect(JSON.parse(localStorage.getItem(PERSIST_KEY) ?? '[]')).toEqual([
      'Europe/London',
    ]);

    cleanup();
    renderPrompt();
    expect(screen.queryByRole('status')).toBeNull();

    process.env.TZ = 'Asia/Tokyo';
    window.dispatchEvent(new Event('focus'));
    expect(
      await screen.findByText(
        'This device is on Tokyo time. Your agents, routines and new events use New York time.'
      )
    ).toBeTruthy();
  });
});
