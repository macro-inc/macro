import type { TimeZoneSettings } from '@service-calendar/generated/schemas/timeZoneSettings';
import { createRoot, createSignal } from 'solid-js';
import { afterAll, afterEach, beforeEach, expect, it, vi } from 'vitest';

const [flag, setFlag] = createSignal({ enabled: true, loading: false });
const [read, setRead] = createSignal<
  | { state: 'pending' }
  | { state: 'failed' }
  | { state: 'answered'; settings: TimeZoneSettings }
>({ state: 'pending' });

vi.mock('@core/context/user', () => ({ useUserId: () => () => 'macro|self' }));

vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarTimeZoneSettingFlagState: () => flag,
}));

vi.mock('@queries/calendar/time-zone', () => ({
  useCalendarTimeZoneQuery: () => ({
    get isPending() {
      return read().state === 'pending';
    },
    get isError() {
      return read().state === 'failed';
    },
    get data() {
      const current = read();
      return current.state === 'answered' ? current.settings : undefined;
    },
    refetch: vi.fn(),
  }),
  useSetCalendarTimeZoneMutation: () => ({ mutate: vi.fn() }),
}));

import { useDefaultTimeZoneState } from './calendar-time-zone';

const systemTimeZone = process.env.TZ;
let dispose: (() => void) | undefined;

function defaultTimeZone() {
  return createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return useDefaultTimeZoneState();
  });
}

beforeEach(() => {
  process.env.TZ = 'Europe/London';
  setFlag({ enabled: true, loading: false });
  setRead({ state: 'pending' });
});

afterEach(() => dispose?.());

afterAll(() => {
  process.env.TZ = systemTimeZone;
});

it('is not known while the flag is still loading', () => {
  setFlag({ enabled: false, loading: true });
  const zone = defaultTimeZone();
  expect(zone.known()).toBe(false);
  expect(zone.timeZone()).toBe('Europe/London');
});

it('is not known while the setting is being read', () => {
  const zone = defaultTimeZone();
  expect(zone.known()).toBe(false);
  expect(zone.timeZone()).toBe('Europe/London');
});

it("is the person's zone once read", () => {
  const zone = defaultTimeZone();
  setRead({
    state: 'answered',
    settings: {
      timeZone: { timeZone: 'Asia/Tokyo', source: 'setting' },
      askToUpdate: true,
    },
  });
  expect(zone.known()).toBe(true);
  expect(zone.timeZone()).toBe('Asia/Tokyo');
});

it("is known and keeps the device's zone when the read fails", () => {
  const zone = defaultTimeZone();
  setRead({ state: 'failed' });
  expect(zone.known()).toBe(true);
  expect(zone.timeZone()).toBe('Europe/London');
});

it("is known and the device's zone when the setting is off", () => {
  setFlag({ enabled: false, loading: false });
  const zone = defaultTimeZone();
  expect(zone.known()).toBe(true);
  expect(zone.timeZone()).toBe('Europe/London');
});
