import { describe, expect, it } from 'vitest';
import {
  canWidenToAllSites,
  newItemDraft,
  pickerItems,
  pickerQuery,
  requestCardState,
  type VaultPickerItem,
} from './request';

const EXPIRES = '2026-12-04T12:00:00Z';
const BEFORE = Date.parse('2026-12-04T11:59:00Z');
const AFTER = Date.parse('2026-12-04T12:00:00Z');

describe('requestCardState', () => {
  it('lets someone who may answer answer an open request until it expires', () => {
    const state = {
      requestId: 'request-1',
      status: 'open' as const,
      answeredBy: null,
      answeredAt: null,
      expiresAt: EXPIRES,
      itemId: null,
      canAnswer: true,
    };
    expect(requestCardState(state, BEFORE)).toEqual({
      t: 'open',
      canAnswer: true,
    });
    expect(requestCardState(state, AFTER)).toEqual({ t: 'expired' });
  });

  it('keeps an open request read-only for someone who may not answer', () => {
    expect(
      requestCardState(
        {
          requestId: 'request-1',
          status: 'open',
          answeredBy: null,
          answeredAt: null,
          expiresAt: EXPIRES,
          itemId: null,
          canAnswer: false,
        },
        BEFORE
      )
    ).toEqual({ t: 'open', canAnswer: false });
  });

  it('shows an answer after the request would have expired', () => {
    expect(
      requestCardState(
        {
          requestId: 'request-1',
          status: 'answered',
          answeredBy: 'macro|owner@example.com',
          answeredAt: '2026-12-04T09:00:00Z',
          expiresAt: EXPIRES,
          itemId: 'item-1',
          canAnswer: false,
        },
        AFTER
      )
    ).toEqual({
      t: 'answered',
      itemId: 'item-1',
      by: 'macro|owner@example.com',
      at: '2026-12-04T09:00:00Z',
    });
  });

  it('reads the declining person from the answer fields', () => {
    expect(
      requestCardState(
        {
          requestId: 'request-1',
          status: 'declined',
          answeredBy: 'macro|owner@example.com',
          answeredAt: '2026-12-04T09:00:00Z',
          expiresAt: EXPIRES,
          itemId: null,
          canAnswer: true,
        },
        BEFORE
      )
    ).toEqual({ t: 'declined', by: 'macro|owner@example.com' });
  });
});

const item = (
  id: string,
  kind: VaultPickerItem['kind'],
  url: string | null
): VaultPickerItem => ({
  id,
  name: id,
  kind,
  url,
  favorite: false,
  creatorId: 'macro|owner@example.com',
  canGrantToAgent: true,
});

const VAULT = [
  item('github-login', 'login', 'https://www.github.com/login'),
  item('gist-login', 'login', 'https://gist.github.com'),
  item('gitlab-login', 'login', 'https://gitlab.com'),
  item('login-without-site', 'login', null),
  item('github-key', 'api', 'https://api.github.com'),
  item('company-card', 'card', null),
  item('github-codes', 'verification_code', null),
];

describe('pickerItems', () => {
  it('offers logins for the asked site and its subdomains only', () => {
    expect(
      pickerItems(VAULT, 'login', 'github.com', false).map((each) => each.id)
    ).toEqual(['github-login', 'gist-login']);
  });

  it('widens to every login when asked, still never other kinds', () => {
    expect(
      pickerItems(VAULT, 'login', 'github.com', true).map((each) => each.id)
    ).toEqual([
      'github-login',
      'gist-login',
      'gitlab-login',
      'login-without-site',
    ]);
    expect(
      canWidenToAllSites({ items: VAULT, more: false }, 'login', 'github.com')
    ).toBe(true);
  });

  it('matches API keys by their endpoint host', () => {
    expect(
      pickerItems(VAULT, 'api_key', 'github.com', false).map((each) => each.id)
    ).toEqual(['github-key']);
  });

  it('offers every card and code item whatever the site', () => {
    expect(
      pickerItems(VAULT, 'card', 'shop.example.com', false).map(
        (each) => each.id
      )
    ).toEqual(['company-card']);
    expect(
      pickerItems(VAULT, 'code', 'github.com', false).map((each) => each.id)
    ).toEqual(['github-codes']);
    expect(
      canWidenToAllSites(
        { items: VAULT, more: true },
        'card',
        'shop.example.com'
      )
    ).toBe(false);
  });
});

describe('canWidenToAllSites', () => {
  const sameSite = [
    item('github-login', 'login', 'https://github.com'),
    item('gist-login', 'login', 'https://gist.github.com'),
  ];

  it('offers other sites past a full page that is all the site', () => {
    expect(
      canWidenToAllSites({ items: sameSite, more: true }, 'login', 'github.com')
    ).toBe(true);
  });

  it('hides the choice when the whole vault is the site', () => {
    expect(
      canWidenToAllSites(
        { items: sameSite, more: false },
        'login',
        'github.com'
      )
    ).toBe(false);
  });
});

describe('pickerQuery', () => {
  const agentUserId = 'macro|agent@example.com';

  it('ranks a login by its site until the viewer types', () => {
    const request = {
      need: 'login',
      host: 'www.GitHub.com',
      agentUserId,
    } as const;
    expect(pickerQuery(request, '', false)).toEqual({
      kind: 'login',
      agentId: agentUserId,
      search: 'github.com',
    });
    expect(pickerQuery(request, '  deploy ', false)).toMatchObject({
      search: 'deploy',
    });
  });

  it('lists every site by name once widened', () => {
    expect(
      pickerQuery({ need: 'login', host: 'github.com', agentUserId }, '', true)
    ).toMatchObject({ search: '' });
  });

  it('never ranks a card by the site it is for', () => {
    expect(
      pickerQuery(
        { need: 'card', host: 'shop.example.com', agentUserId },
        '',
        false
      )
    ).toEqual({ kind: 'card', agentId: agentUserId, search: '' });
  });
});

describe('newItemDraft', () => {
  it('prefills a login with the site and an API key with its endpoint, private by default', () => {
    const labelOf = (field: string) => field;
    expect(newItemDraft('login', 'www.github.com', labelOf)).toMatchObject({
      name: 'github.com',
      kind: 'login',
      url: 'https://github.com',
      private: true,
    });
    expect(newItemDraft('api_key', 'api.github.com', labelOf)).toMatchObject({
      kind: 'api',
      url: 'https://api.github.com',
      private: true,
    });
  });

  it('names a card for the site but never ties it to one', () => {
    expect(
      newItemDraft('card', 'shop.example.com', (field) => field)
    ).toMatchObject({
      name: 'shop.example.com',
      kind: 'card',
      url: '',
      private: true,
      values: {
        fields: [
          { label: 'expires', value: '' },
          { label: 'securityCode', value: '' },
        ],
      },
    });
  });
});
