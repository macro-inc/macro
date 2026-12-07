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
  develop: unused,
  memory: {
    policy: unused,
    catalog: unused,
    recall: unused,
    remember: unused,
    forget: unused,
    prune: unused,
  },
};
