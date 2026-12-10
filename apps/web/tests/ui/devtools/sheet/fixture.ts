import type { DevtoolsFixture } from '../fake-client';

/** The source the sheet spec's tabs read their rows from. */
export default {
  id: 'sheet',
  title: 'Sheet fixture',
  snapshot: { rows: ['First row', 'Second row'] },
} satisfies DevtoolsFixture;
