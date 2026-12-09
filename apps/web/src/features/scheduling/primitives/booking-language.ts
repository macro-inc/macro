import {
  DEFAULT_LANGUAGE,
  interfaceLanguage,
  type Language,
  ownInterfaceLanguage,
  showInEnglish,
} from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import { createSignal, onCleanup } from 'solid-js';
import { z } from 'zod';
import type { BookingLanguage } from '../context/booking-language';

const STORAGE_KEY = 'booking-page-language-v1';

const storedChoiceSchema = z.literal(DEFAULT_LANGUAGE);

/**
 * Booking pages speak the visitor's own language until they choose English,
 * which this device remembers for every booking page: the booking page, its
 * receipt, rescheduling and cancelling. Create it once around those pages;
 * the rest of the app speaks the visitor's language again once it is
 * disposed. A page `framed` on a website has no switch, so it keeps the
 * visitor's language whatever this device remembers.
 */
export function createBookingLanguage(options: {
  framed: boolean;
}): BookingLanguage {
  const [english, setEnglish] = makePersistedState(createSignal(false), {
    storages: {
      restore: () => {
        try {
          return storedChoiceSchema.safeParse(localStorage.getItem(STORAGE_KEY))
            .success
            ? true
            : undefined;
        } catch {
          return undefined;
        }
      },
      write: (on) => {
        try {
          if (on) localStorage.setItem(STORAGE_KEY, DEFAULT_LANGUAGE);
          else localStorage.removeItem(STORAGE_KEY);
        } catch {
          // Storage may be unavailable; the choice still holds on this page.
        }
      },
    },
  });
  if (!options.framed) showInEnglish(english());
  onCleanup(() => showInEnglish(false));
  return {
    own: () => {
      const own = ownInterfaceLanguage();
      return own === DEFAULT_LANGUAGE ? undefined : own;
    },
    shown: interfaceLanguage,
    choose: (language: Language) => {
      const on = language === DEFAULT_LANGUAGE;
      setEnglish(on);
      showInEnglish(on);
    },
  };
}
