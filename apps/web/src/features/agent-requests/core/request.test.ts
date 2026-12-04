import { describe, expect, it } from 'vitest';
import type { PasswordItem } from '../../passwords/core/types';
import {
  canWidenToAllSites,
  newItemDraft,
  pickerItems,
  requestCardState,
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
  kind: PasswordItem['kind'],
  url: string | null
): PasswordItem => ({
  id,
  teamId: 'team-1',
  name: id,
  kind,
  url,
  folderId: null,
  favorite: false,
  version: 1,
  hasTotp: false,
  shared: false,
  shareCount: 0,
  sharedWithTeam: true,
  canManage: true,
  canEdit: true,
  credentialUse: null,
  cardBrand: null,
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  lastUsedAt: null,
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
    ).toEqual(['gist-login', 'github-login']);
  });

  it('widens to every login when asked, still never other kinds', () => {
    expect(
      pickerItems(VAULT, 'login', 'github.com', true).map((each) => each.id)
    ).toEqual([
      'gist-login',
      'github-login',
      'gitlab-login',
      'login-without-site',
    ]);
    expect(canWidenToAllSites(VAULT, 'login', 'github.com')).toBe(true);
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
    expect(canWidenToAllSites(VAULT, 'card', 'shop.example.com')).toBe(false);
  });
});

describe('newItemDraft', () => {
  it('prefills a login with the site and an API key with its endpoint', () => {
    const labelOf = (field: string) => field;
    expect(newItemDraft('login', 'www.github.com', labelOf)).toMatchObject({
      name: 'github.com',
      kind: 'login',
      url: 'https://github.com',
    });
    expect(newItemDraft('api_key', 'api.github.com', labelOf)).toMatchObject({
      kind: 'api',
      url: 'https://api.github.com',
    });
  });

  it('names a card for the site but never ties it to one', () => {
    expect(
      newItemDraft('card', 'shop.example.com', (field) => field)
    ).toMatchObject({
      name: 'shop.example.com',
      kind: 'card',
      url: '',
      values: {
        fields: [
          { label: 'expires', value: '' },
          { label: 'securityCode', value: '' },
        ],
      },
    });
  });
});
