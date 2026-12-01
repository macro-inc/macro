import type { Kit } from '../kit.ts';

const unused = async (): Promise<never> => {
  throw new Error('not used here');
};

/** A self area for tests that never reach it. */
export const unusedSelf: Kit['self'] = {
  history: unused,
  note: unused,
  think: unused,
  schedules: unused,
  propose: unused,
};
