import { describe, expect, it } from 'vitest';
import {
  mapBoolean,
  mapCallStatus,
  mapChannelType,
  mapDocumentSubType,
  mapEmailAttachment,
  mapEmailShared,
  mapEmailView,
  mapGithubPullRequestReviewStatus,
  mapGithubPullRequestState,
  mapNotificationState,
  mapString,
  UnsupportedGraphqlSoupError,
} from './filter-ast';

// Each shared value mapper, value by value, against the GraphQL enum the
// server takes. The filter compilers share these mappers, so comparing one
// compiler with the other cannot catch a wrong value here.

const MAPPED: [string, unknown, string, (value: unknown) => unknown][] = [
  ['notification state', 'unseen', 'UNSEEN', mapNotificationState],
  ['notification state', 'seen', 'SEEN', mapNotificationState],
  ['notification state', 'done', 'DONE', mapNotificationState],
  ['document subtype', 'task', 'TASK', mapDocumentSubType],
  ['document subtype', 'snippet', 'SNIPPET', mapDocumentSubType],
  ['document subtype', 'skill', 'SKILL', mapDocumentSubType],
  ['channel type', 'public', 'PUBLIC', mapChannelType],
  ['channel type', 'private', 'PRIVATE', mapChannelType],
  ['channel type', 'direct_message', 'DIRECT_MESSAGE', mapChannelType],
  ['channel type', 'team', 'TEAM', mapChannelType],
  ['shared email', 'exclude', 'EXCLUDE', mapEmailShared],
  ['shared email', 'include', 'INCLUDE', mapEmailShared],
  ['shared email', 'only', 'ONLY', mapEmailShared],
  ['call status', 'ATTENDED', 'ATTENDED', mapCallStatus],
  ['call status', 'MISSED', 'MISSED', mapCallStatus],
  ['call status', 'UNATTENDED', 'UNATTENDED', mapCallStatus],
  ['email attachment', 'pdf', 'PDF', mapEmailAttachment],
  ['email attachment', 'image', 'IMAGE', mapEmailAttachment],
  ['email attachment', 'document', 'DOCUMENT', mapEmailAttachment],
  ['pull request state', 'open', 'OPEN', mapGithubPullRequestState],
  ['pull request state', 'closed', 'CLOSED', mapGithubPullRequestState],
  ['pull request state', 'merged', 'MERGED', mapGithubPullRequestState],
  ['review status', 'none', 'NONE', mapGithubPullRequestReviewStatus],
  ['review status', 'required', 'REQUIRED', mapGithubPullRequestReviewStatus],
  ['review status', 'approved', 'APPROVED', mapGithubPullRequestReviewStatus],
  [
    'review status',
    'changes_requested',
    'CHANGES_REQUESTED',
    mapGithubPullRequestReviewStatus,
  ],
];

const REJECTED: [string, unknown, (value: unknown) => unknown][] = [
  ['notification state', 'UNSEEN', mapNotificationState],
  ['document subtype', 'TASK', mapDocumentSubType],
  ['document subtype', 1, mapDocumentSubType],
  ['channel type', 'dm', mapChannelType],
  ['shared email', 'INCLUDE', mapEmailShared],
  ['call status', 'attended', mapCallStatus],
  ['call status', undefined, mapCallStatus],
  ['email attachment', 'PDF', mapEmailAttachment],
  ['pull request state', 'OPEN', mapGithubPullRequestState],
  ['pull request state', 1, mapGithubPullRequestState],
  ['review status', 'changes-requested', mapGithubPullRequestReviewStatus],
];

describe('GraphQL value mappers', () => {
  it.each(MAPPED)('maps the %s %j to %s', (_name, value, expected, map) => {
    expect(map(value)).toBe(expected);
  });

  it.each(REJECTED)('rejects the %s %j', (_name, value, map) => {
    expect(() => map(value)).toThrow(UnsupportedGraphqlSoupError);
  });

  it.each([
    ['inbox', 'INBOX'],
    ['drafts', 'DRAFTS'],
    ['sent', 'SENT'],
    ['all', 'ALL'],
    ['spam', 'SPAM'],
    ['trash', 'TRASH'],
    [undefined, undefined],
  ] as const)('maps the email view %j to %j', (view, expected) => {
    expect(mapEmailView(view)).toBe(expected);
  });

  it('rejects an unknown email view', () => {
    expect(() => mapEmailView('INBOX')).toThrow(UnsupportedGraphqlSoupError);
  });

  it('passes booleans and strings through and rejects other types', () => {
    expect(mapBoolean(true, 'field')).toBe(true);
    expect(mapBoolean(false, 'field')).toBe(false);
    expect(mapString('value', 'field')).toBe('value');
    expect(() => mapBoolean('true', 'field')).toThrow('field must be boolean');
    expect(() => mapString(1, 'field')).toThrow('field must be string');
  });
});
