import { FIG_LIBRARY_DESIGNS_INPUT } from '@app/features/block-fig/queries/fig-libraries';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { expect, it, vi } from 'vitest';
import { QUICK_ACCESS_AGENT_SESSIONS_INPUT } from '../quick-access-agent-sessions';
import { QUICK_ACCESS_INITIATIVES_INPUT } from '../quick-access-initiatives';
import { QUICK_ACCESS_SKILLS_INPUT } from '../quick-access-skills';
import { QUICK_ACCESS_SNIPPETS_INPUT } from '../quick-access-snippets';
import { SLASH_MENU_PULL_REQUESTS_INPUT } from '../slash-menu-pull-requests';
import { firstPageRecord, recordedFirstPage } from './first-page-golden';

// Only the inputs are under test; keep the feeds' readers out.
vi.mock('@entity', () => ({}));
vi.mock('../items', () => ({
  QUICK_ACCESS_FEED_OPTIONS: { ignoresNotifications: true },
  useSoupItemsQuery: vi.fn(),
}));
vi.mock('../bots/bots', () => ({ useBotsQuery: vi.fn() }));
vi.mock('@queries/storage/binary-document', () => ({}));
vi.mock('@service-storage/util/fetchBinary', () => ({}));
vi.mock('./soup-entity', () => ({ graphqlSoupEntity: vi.fn() }));

/** Feeds that show no unread state, so they read the preview projection. */
const FEEDS: [string, SoupInitialInput][] = [
  ['qa.agent-sessions', QUICK_ACCESS_AGENT_SESSIONS_INPUT],
  ['qa.skills', QUICK_ACCESS_SKILLS_INPUT],
  ['qa.snippets', QUICK_ACCESS_SNIPPETS_INPUT],
  ['qa.initiatives', QUICK_ACCESS_INITIATIVES_INPUT],
  ['slash-menu.pull-requests', SLASH_MENU_PULL_REQUESTS_INPUT],
  ['fig.library-designs', FIG_LIBRARY_DESIGNS_INPUT],
];

it.each(FEEDS)(
  '%s sends the first page and input key it sent before',
  (name, input) => {
    expect(firstPageRecord(input, 'preview')).toEqual(recordedFirstPage(name));
  }
);
