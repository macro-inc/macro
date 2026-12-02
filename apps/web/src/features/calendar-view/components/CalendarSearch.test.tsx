import { useSearchSoupQuery } from '@queries/soup/search';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';

vi.mock('@app/features/calendar/hooks/use-calendar-ui-flag', () => ({
  useCalendarSearchUiFlag: () => () => true,
}));
vi.mock('@app/features/calendar/components/CalendarViewContext', () => ({
  useCalendarView: () => ({
    sourceById: () => new Map(),
    sourcesReady: () => true,
    isSourceVisible: () => true,
  }),
}));
vi.mock('@app/features/calendar/hooks/use-calendar-occurrence-data', () => ({
  useCalendarOccurrenceData: () => ({
    occurrencesQuery: { isSuccess: false },
    events: () => [],
  }),
}));
vi.mock('@queries/calendar/mention-preview', () => ({
  useCalendarSearchPreviewsQuery: () => ({ isSuccess: false, data: undefined }),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ splitHotkeyScope: 'split' }),
}));
vi.mock('@core/hotkey/hotkeys', () => ({
  registerHotkey: () => ({ dispose: () => {} }),
}));
vi.mock('./use-open-event-composer', () => ({
  useOpenEventComposer: () => async () => {},
}));
vi.mock('@queries/soup/search', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/soup/search')>()),
  useSearchSoupQuery: vi.fn(),
}));

import { CalendarSearch } from './CalendarSearch';

afterEach(() => vi.mocked(useSearchSoupQuery).mockReset());

it('searches events from the first character, as every other search does', () => {
  const enabled: Array<() => boolean> = [];
  vi.mocked(useSearchSoupQuery).mockImplementation((_args, options) => {
    enabled.push(() => Boolean(options?.().enabled));
    return {
      data: [],
      isPending: false,
      isFetching: false,
      isFetchingNextPage: false,
      isError: false,
    } as unknown as ReturnType<typeof useSearchSoupQuery>;
  });
  render(() => <CalendarSearch page />);
  const field = screen.getByRole('searchbox');
  expect(screen.getByText("Type part of an event's title.")).toBeTruthy();
  expect(enabled.at(-1)?.()).toBe(false);

  fireEvent.input(field, { target: { value: '""' } });
  expect(enabled.at(-1)?.()).toBe(false);
  expect(screen.getByText("Type part of an event's title.")).toBeTruthy();

  fireEvent.input(field, { target: { value: 's' } });

  expect(enabled.at(-1)?.()).toBe(true);
  expect(screen.queryByText("Type part of an event's title.")).toBeNull();
});
