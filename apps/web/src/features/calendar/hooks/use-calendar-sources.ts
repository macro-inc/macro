import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import { queryReadyGate } from '@queries/gate';
import { createMemo } from 'solid-js';
import { providerCalendarColor } from '../core/calendar-color';
import type { CalendarSource } from '../types';
import { DEFAULT_CALENDAR_SOURCE } from '../types';
import { useCalendarPreferences } from '../utils/preferences';

/** Query-backed calendar sources with presentation colors, grouped by account. */
export function useCalendarSources() {
  const [preferences] = useCalendarPreferences();
  const calendarsQuery = useVisibleCalendarsQuery();
  const sources = createMemo<CalendarSource[]>(() => {
    // A failed refetch keeps the cached calendars, and with them their colors.
    const calendars = queryReadyGate(calendarsQuery)
      ? calendarsQuery.data
      : undefined;
    if (!calendars || calendars.length === 0) {
      return [DEFAULT_CALENDAR_SOURCE];
    }

    return calendars.map((calendar) => {
      // A color saved in this browser before colors moved to the account
      // shows until its upload is confirmed (`useUploadBrowserCalendarColors`).
      const ownColor =
        calendar.customColor ?? preferences.sourceColors[calendar.id];
      const pickedColor =
        ownColor ??
        preferences.accountColors[
          calendar.emailLinkId ?? calendar.emailAddress ?? calendar.id
        ];
      const providerColor = providerCalendarColor(
        calendar.provider,
        calendar.color
      );
      return {
        id: calendar.id,
        provider: calendar.provider,
        capabilities: calendar.capabilities,
        name: calendar.name,
        color: pickedColor ?? providerColor ?? DEFAULT_CALENDAR_SOURCE.color,
        hasCustomColor: ownColor !== undefined && ownColor !== null,
        hasPickedColor: pickedColor !== undefined && pickedColor !== null,
        emailAddress: calendar.emailAddress,
        emailLinkId: calendar.emailLinkId,
        isPrimary: calendar.isPrimary,
        isSubscription: calendar.isSubscription,
        syncError: calendar.syncError ?? undefined,
      };
    });
  });
  const sourceById = createMemo(
    () => new Map(sources().map((source) => [source.id, source]))
  );
  // A failed lookup still permits the default source; a pending one must not
  // briefly paint every event with the default color.
  const sourcesReady = () => !calendarsQuery.isPending;

  return { calendarsQuery, sourceById, sources, sourcesReady };
}
