import type { Page } from '@playwright/test';
import { routeFlagPig } from '../../flagpig-fake';

/**
 * Serves the flags a fixture URL stands for, then the spec's own `flags`:
 * `?columns` is a person with the columns flag; without it the columns flag
 * is off, so the header shows the layout, Sort and Group buttons. The fixture
 * can't set flags itself: the app takes a remote flag only from its flag
 * source. Call after the spec's own routes and before `page.goto`.
 */
export function routeFixtureFlags(
  page: Page,
  search: string,
  flags: Record<string, boolean> = {}
): Promise<void> {
  return routeFlagPig(page, {
    'enable-task-columns': new URLSearchParams(search).has('columns'),
    ...flags,
  });
}
