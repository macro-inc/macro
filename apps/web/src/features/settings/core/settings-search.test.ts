import { SETTINGS_TAB_GROUPS } from '@core/constant/settingsTabsConfig';
import { describe, expect, it } from 'vitest';
import { searchSettings } from './settings-search';

const search = (query: string) => searchSettings(SETTINGS_TAB_GROUPS, query);
describe('individual settings search', () => {
  it('finds and targets CRM default currency without knowing its page', () => {
    for (const query of ['currency', 'default currency', 'deal money', 'cad']) {
      expect(search(query)[0]).toMatchObject({
        tab: 'CRM',
        title: 'Default currency',
        target: 'default-currency',
      });
    }
  });
  it('finds agent tools on the unified Integrations page', () => {
    expect(
      search('agent apps').find(
        (result) => result.title === 'Agent apps and tools'
      )
    ).toMatchObject({ tab: 'Connected' });
  });
  it('keeps calendar connections searchable without removed booking settings', () => {
    expect(
      search('calendar color').find(
        (result) => result.title === 'Connected calendars'
      )
    ).toMatchObject({
      tab: 'Calendar',
      target: 'connected-calendars',
    });
    expect(search('working hours')).toEqual([]);
    expect(search('reschedule')).toEqual([]);
  });
  it('finds and targets every Calendar setting by its English words', () => {
    const calendarHit = (query: string, title: string) =>
      search(query).find(
        (result) => result.tab === 'Calendar' && result.title === title
      )?.target;

    expect(calendarHit('time zone', 'Your time zone')).toBe('your-time-zone');
    expect(
      calendarHit('time zone', 'Ask when this device is in another time zone')
    ).toBe('ask-when-this-device-is-in-another-time-zone');
    expect(calendarHit('share', 'Team sharing')).toBe('team-sharing');
    expect(calendarHit('sharing', 'Team sharing')).toBe('team-sharing');
    expect(calendarHit('share with teammates', 'Team sharing')).toBe(
      'team-sharing'
    );
    expect(calendarHit('busy', 'Busy calendars')).toBe('connected-calendars');
    expect(calendarHit('turn off calendar', 'Calendar accounts')).toBe(
      'calendar-accounts'
    );
    expect(calendarHit('countdown', 'Next meeting countdown')).toBe(
      'next-meeting-countdown'
    );
  });
  it('lists the calendar time zone and team sharing only while their flags are on', () => {
    const calendarTitles = (
      query: string,
      options: { calendarTimeZone?: boolean; calendarTeamSharing?: boolean }
    ) =>
      searchSettings(SETTINGS_TAB_GROUPS, query, options)
        .filter((result) => result.tab === 'Calendar')
        .map((result) => result.title);

    expect(calendarTitles('time zone', { calendarTimeZone: true })).toContain(
      'Your time zone'
    );
    expect(calendarTitles('time zone', { calendarTimeZone: false })).toEqual(
      []
    );
    expect(
      calendarTitles('teammates', { calendarTeamSharing: true })
    ).toContain('Team sharing');
    expect(calendarTitles('teammates', { calendarTeamSharing: false })).toEqual(
      []
    );
  });
  it('finds Agents › Defaults only while conversation defaults are on', () => {
    const defaults = (conversationDefaults: boolean) =>
      searchSettings(SETTINGS_TAB_GROUPS, 'default model', {
        conversationDefaults,
      }).find((result) => result.title === 'Defaults');

    expect(defaults(true)).toMatchObject({ tab: 'Agents', target: 'defaults' });
    expect(defaults(false)).toBeUndefined();
  });
  it('finds and targets a signature without knowing its page', () => {
    expect(search('signatre')[0]).toMatchObject({
      tab: 'Email',
      title: 'Email signatures',
      target: 'signatures',
    });
  });
  it('finds the interface language in English and in each language', () => {
    for (const query of ['lang', 'language', 'Sprache', 'idioma', '言語']) {
      expect(search(query)[0]).toMatchObject({
        tab: 'Appearance',
        title: 'Interface language',
        target: 'language',
      });
    }
  });
  it('tolerates transposed and wrong letters', () => {
    expect(search('singature')[0].title).toBe('Email signatures');
    expect(search('signoture')[0].title).toBe('Email signatures');
  });
  it('requires every word and combines page and setting terms', () => {
    expect(search('calendar color').map((item) => item.title)).toContain(
      'Connected calendars'
    );
    expect(search('email digest')[0].target).toBe('email-digest');
    expect(search('signature xyz123')).toEqual([]);
  });
  it('ranks a specific control above a broad keyword match', () => {
    expect(search('theme')[0].title).toBe('Color theme');
    expect(search('replies').some((item) => item.tab === 'Notifications')).toBe(
      true
    );
  });
  it('never returns pages excluded by feature or permission gates', () => {
    const groups = SETTINGS_TAB_GROUPS.map((group) => ({
      ...group,
      items: group.items.filter((item) => item.tab !== 'Email'),
    }));
    expect(searchSettings(groups, 'signature')).toEqual([]);
  });
  it('keeps runtime credentials separate from Macro API keys', () => {
    expect(search('cursor')[0].tab).toBe('Harness');
    expect(search('cursor').some((item) => item.tab === 'API Keys')).toBe(
      false
    );
  });
  it('finds the email row style except on phones', () => {
    const rowStyle = (options?: { emailRowStyle: boolean }) =>
      searchSettings(SETTINGS_TAB_GROUPS, 'row style', options).some(
        (result) => result.title === 'Email row style'
      );
    expect(rowStyle()).toBe(true);
    expect(rowStyle({ emailRowStyle: false })).toBe(false);
  });
  it('finds the email thread order on phones too', () => {
    const threadOrder = (options?: { emailRowStyle: boolean }) =>
      searchSettings(SETTINGS_TAB_GROUPS, 'newest first', options).some(
        (result) => result.title === 'Email thread order'
      );
    expect(threadOrder()).toBe(true);
    expect(threadOrder({ emailRowStyle: false })).toBe(true);
  });
  it('finds the desktop download only where Downloads offers it', () => {
    const desktopDownload = (options?: { desktopDownload: boolean }) =>
      searchSettings(SETTINGS_TAB_GROUPS, 'download mac', options).some(
        (result) => result.title === 'Download the desktop app'
      );
    expect(desktopDownload()).toBe(true);
    expect(desktopDownload({ desktopDownload: false })).toBe(false);
  });
  it('lists the Agent pings setting only while agent notifications are on', () => {
    const agentPings = (agentNotifications?: boolean) =>
      searchSettings(SETTINGS_TAB_GROUPS, 'agent pings', {
        agentNotifications,
      }).filter((result) => result.title.startsWith('Agent pings'));

    expect(agentPings(true)).toMatchObject([{ tab: 'Notifications' }]);
    expect(agentPings(false)).toEqual([]);
    // Other notification settings stay searchable.
    expect(
      searchSettings(SETTINGS_TAB_GROUPS, 'routine runs', {
        agentNotifications: false,
      })[0]
    ).toMatchObject({ tab: 'Notifications' });
  });
  it('lists WhatsApp on mobile only while linked WhatsApp is on', () => {
    const whatsappOnMobile = (whatsappLinked?: boolean) =>
      searchSettings(SETTINGS_TAB_GROUPS, 'whatsapp mobile', {
        whatsappLinked,
      }).filter((result) => result.title === 'WhatsApp on mobile');

    expect(whatsappOnMobile(true)).toMatchObject([
      { tab: 'Notifications', target: 'whatsapp-on-mobile' },
    ]);
    expect(whatsappOnMobile(false)).toEqual([]);
  });
  it('finds the team members page for inviting people', () => {
    for (const query of ['invite', 'members', 'team members', 'teammates']) {
      expect(search(query)[0]).toMatchObject({
        tab: 'Team Members',
        group: 'Team',
      });
    }
    expect(search('pending invites')[0]).toMatchObject({
      tab: 'Team Members',
      target: 'pending-invites',
    });
  });
  it('finds the team join preference when searching for join notifications', () => {
    expect(search('member joins')[0]).toMatchObject({
      tab: 'Notifications',
      target: 'team',
    });
  });
  it('finds team connections on Integrations', () => {
    expect(search('slack import')[0].tab).toBe('Connected');
    expect(search('team github')[0].tab).toBe('Connected');
  });
  it('finds the GitHub pull request click preference under Integrations', () => {
    expect(
      search('github pull request').find(
        (result) => result.title === 'When clicking a GitHub pull request'
      )
    ).toMatchObject({ tab: 'Connected', target: 'github' });
  });
  it('finds and targets each integration row by name', () => {
    expect(search('granola')[0]).toMatchObject({
      tab: 'Connected',
      target: 'granola',
    });
    expect(search('outlook')[0]).toMatchObject({
      tab: 'Connected',
      target: 'outlook',
    });
    expect(search('claude code')[0]).toMatchObject({
      tab: 'Connected',
      target: 'claude-code-codex-and-chatgpt',
    });
  });
  it('has no results for empty or unrelated queries', () => {
    expect(search('  ')).toEqual([]);
    expect(search('xyz123')).toEqual([]);
  });
  it('finds a page by its translated label and by its English label', () => {
    const billing = SETTINGS_TAB_GROUPS.flatMap((group) => group.items).find(
      (item) => item.tab === 'Billing'
    );
    if (!billing) throw new Error('Billing tab missing');
    const groups = [
      {
        id: 'personal',
        label: '個人',
        items: [{ ...billing, label: '請求', englishLabel: 'Billing' }],
      },
    ];
    expect(searchSettings(groups, '請求')[0]).toMatchObject({
      tab: 'Billing',
      title: '請求',
    });
    expect(searchSettings(groups, 'billing')[0]?.tab).toBe('Billing');
  });
});
