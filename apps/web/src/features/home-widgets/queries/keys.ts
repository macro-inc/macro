import { createQueryKeys } from '@lukemorales/query-key-factory';

export const homeWidgetKeys = createQueryKeys('home-widgets', {
  /** The caller's Home widgets, in order. */
  list: null,
});
