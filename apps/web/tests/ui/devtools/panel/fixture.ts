import type { DevtoolsFixture } from '../fake-client';

/** A source with no tab definition, so the panel gives it the generic tab. */
export default {
  id: 'panel-fixture',
  title: 'Panel fixture',
  snapshot: { windows: 1, note: 'from the panel fixture' },
} satisfies DevtoolsFixture;
