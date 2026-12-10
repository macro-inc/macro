import type { ValidHotkey } from '@core/hotkey/types';
import { describe, expect, it } from 'vitest';
import { buildSidebarLinks, type SidebarItem } from './sidebar';

const linksOnKey = (links: SidebarItem[], key: ValidHotkey) =>
  links
    .filter((link) => [link.hotkey].flat().includes(key))
    .map((link) => link.id);

describe('buildSidebarLinks', () => {
  it('sends g i to Notifications and g h to Home', () => {
    const links = buildSidebarLinks(false, false, false, false, true);
    expect(linksOnKey(links, 'i')).toEqual(['notifications']);
    expect(linksOnKey(links, 'h')).toEqual(['home']);
  });

  it('gives every go-to letter one destination, with Sent on g s and Projects on g p', () => {
    for (const flag of [false, true]) {
      const links = buildSidebarLinks(flag, flag, flag, flag, flag);
      const keys = links.flatMap((link) => [link.hotkey ?? []].flat());
      expect(keys).toEqual([...new Set(keys)]);
      expect(linksOnKey(links, 's')).toEqual(['mail']);
      expect(linksOnKey(links, 't')).toEqual(['tasks']);
      expect(linksOnKey(links, 'p')).toEqual(['tasks']);
      const projects = links.find((link) => [link.hotkey].flat().includes('p'));
      expect(projects?.search).toEqual({
        tasks: { tab: ['my-projects'] },
        projects: {},
      });
    }
  });
});

it('omits CRM navigation and its hotkey for a denied member', () => {
  const denied = buildSidebarLinks(false, false, false, false, false);
  expect(denied.some((link) => link.id === 'companies')).toBe(false);
  expect(linksOnKey(denied, 'o')).toEqual([]);
  const allowed = buildSidebarLinks(false, false, false, false, true);
  expect(linksOnKey(allowed, 'o')).toEqual(['companies']);
});
