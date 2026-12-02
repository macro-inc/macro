import { thrownResultErrorHasCode } from '@core/util/result';

/**
 * Whether the service refused a search of operators alone for want of a
 * word: a service from before a sender could list with no word refuses a
 * sender alone, which reads as waiting for a word, as it did then, not as a
 * failed search.
 */
export const searchWantsAWord = (error: unknown) =>
  thrownResultErrorHasCode(error, 'OPERATORS_NEED_A_WORD');
