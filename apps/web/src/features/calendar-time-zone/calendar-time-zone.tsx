import { inEnglishWhen, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import {
  useCalendarTimeZoneQuery,
  useSetCalendarTimeZoneMutation,
} from '@queries/calendar/time-zone';
import type { SetTimeZoneSettingsBody } from '@service-calendar/generated/schemas/setTimeZoneSettingsBody';
import { createSignal, onCleanup } from 'solid-js';
import { useCalendarTimeZoneSettingFlagState } from '../calendar/hooks/use-calendar-ui-flag';
import { deviceTimeZone } from './core/time-zone';

/**
 * The device's zone, read again whenever the app comes back to the
 * foreground: a laptop that flew somewhere reports its new zone then.
 */
export function createDeviceTimeZone() {
  const [zone, setZone] = createSignal(deviceTimeZone());
  const refresh = () => setZone(deviceTimeZone());
  window.addEventListener('focus', refresh);
  document.addEventListener('visibilitychange', refresh);
  onCleanup(() => {
    window.removeEventListener('focus', refresh);
    document.removeEventListener('visibilitychange', refresh);
  });
  return zone;
}

/**
 * The person's time zone settings, shared by Settings, the prompt and defaults.
 * `english` keeps a failed save's toast in English on a settings page that
 * isn't translated yet.
 */
export function useCalendarTimeZone(options: { english?: boolean } = {}) {
  const flag = useCalendarTimeZoneSettingFlagState();
  const enabled = () => flag().enabled;
  const userId = useUserId();
  const query = useCalendarTimeZoneQuery(userId, enabled);
  const save = useSetCalendarTimeZoneMutation();
  const change = (body: SetTimeZoneSettingsBody, failure?: string) => {
    const user = userId();
    if (!user) return;
    save.mutate(
      { userId: user, ...body },
      { onError: () => failure && toast.failure(failure) }
    );
  };
  const settings = () =>
    enabled() && !query.isPending ? query.data : undefined;
  const saveFailed = () =>
    inEnglishWhen(options.english, () =>
      t('calendarPrompt.timeZoneSaveFailed')
    );
  return {
    enabled,
    /** The settings, once read; `undefined` while loading or after a failed read. */
    settings,
    get pending() {
      return enabled() && query.isPending;
    },
    get error() {
      return enabled() && query.isError && query.data === undefined;
    },
    /**
     * Whether the person's zone is settled: the flag is known and, while it
     * is on, the read has finished, whether or not it failed.
     */
    get known() {
      return !flag().loading && !(enabled() && query.isPending);
    },
    retry: () => query.refetch(),
    /** The zone the person keeps time in, when one is known. */
    timeZone: (): string | undefined => settings()?.timeZone?.timeZone,
    setTimeZone: (timeZone: string) => change({ timeZone }, saveFailed()),
    setAskToUpdate: (askToUpdate: boolean) =>
      change({ askToUpdate }, saveFailed()),
    /** Store the device's zone as a first value, quietly: nobody asked for it. */
    prefill: (timeZone: string) => change({ timeZone }),
  };
}

/**
 * The zone a new event, routine or reminder starts in: the person's own while
 * the setting is on and known, else the device's.
 */
export function useDefaultTimeZone() {
  return useDefaultTimeZoneState().timeZone;
}

/**
 * The default zone and whether it is settled yet. Until it is, the default
 * is the device's, and it can change once when the person's zone arrives.
 */
export function useDefaultTimeZoneState() {
  const settings = useCalendarTimeZone();
  return {
    timeZone: () => settings.timeZone() ?? deviceTimeZone() ?? 'UTC',
    known: () => settings.known,
  };
}
