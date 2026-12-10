import { t } from '@app/lib/i18n';
import { useKeyedPersistentToasts } from '@core/component/Toast/useKeyedPersistentToasts';
import GlobeIcon from '@icon/system/regular/globe.svg';
import { createEffect, createMemo, on } from 'solid-js';
import { useCalendarTimeZone } from '../calendar-time-zone';
import {
  timeZonePlace,
  timeZonePromptKey,
  timeZonePromptState,
} from '../core/time-zone';
import { createDeviceTimeZone } from '../device-time-zone';

/**
 * Keeps the person's time zone current from their device, as Google
 * Calendar's "Ask to update my primary time zone" does. With no zone known
 * at all (no setting, no primary calendar zone), the device's becomes the
 * setting once, without asking. Otherwise, while the device is in another
 * zone, a prompt offers to switch. Not now hides it for that zone until the
 * device leaves it; Settings › Calendar turns the prompt off.
 */
export function CalendarTimeZonePrompt() {
  const timeZone = useCalendarTimeZone();
  const deviceZone = createDeviceTimeZone();
  const state = createMemo(() =>
    timeZonePromptState(timeZone.settings(), deviceZone())
  );

  // Once per page: a refused write must not retry on every settings read.
  let prefilled = false;
  createEffect(
    on(state, (current) => {
      if (current.kind !== 'prefill' || prefilled) return;
      prefilled = true;
      timeZone.prefill(current.deviceZone);
    })
  );

  useKeyedPersistentToasts({
    items: () => {
      const current = state();
      return current.kind === 'ask' ? [current] : [];
    },
    key: (ask) => timeZonePromptKey(ask.deviceZone),
    persistKey: 'macro:calendar-time-zone-prompt:dismissed',
    // Until the settings load, an empty list means "don't know yet".
    itemsLoaded: () => state().kind !== 'waiting',
    toast: (ask, dismiss) => ({
      // Read as the toast renders, so a language that arrives or changes
      // after the prompt opens reaches its title and buttons too.
      get title() {
        return t('calendarPrompt.timeZoneTitle');
      },
      icon: GlobeIcon,
      color: 'var(--color-accent)',
      get dismissLabel() {
        return t('calendarPrompt.notNow');
      },
      // The toast lives as long as the device stays in this zone, so it
      // reads the person's zone as it is now, not as it was when it opened.
      content(): string {
        return t('calendarPrompt.timeZoneContent', {
          device: timeZonePlace(ask.deviceZone),
          current: timeZonePlace(timeZone.timeZone() ?? ask.timeZone),
        });
      },
      actions: [
        {
          get label() {
            return t('calendarPrompt.timeZoneAction', {
              device: timeZonePlace(ask.deviceZone),
            });
          },
          onClick: () => {
            dismiss();
            timeZone.setTimeZone(ask.deviceZone);
          },
        },
      ],
    }),
  });

  return null;
}
