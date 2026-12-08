import { defineBlock, type ExtractLoadType, LoadErrors } from '@core/block';
import { lazy } from '@core/util/lazy';
import { ok } from 'neverthrow';
import { CalendarBlockSkeleton } from './components/calendar-block-skeleton';
import { CALENDAR_BLOCK_ID } from './types';

export const definition = defineBlock({
  loading: CalendarBlockSkeleton,
  name: 'calendar',
  description: 'View calendar events',
  component: lazy(() => import('./CalendarBlockAdapter')),
  liveTrackingEnabled: false,
  openTrackingEnabled: false,
  async load(source, _intent) {
    if (source.type !== 'dss') return LoadErrors.MISSING;
    if (source.id !== CALENDAR_BLOCK_ID) return LoadErrors.INVALID;
    return ok({ id: source.id });
  },
  accepted: {},
});

export type CalendarData = ExtractLoadType<(typeof definition)['load']>;
