import { describe, expect, it } from 'vitest';
import { inviteeId, reachedInvitee, withInvitee } from './invitee';

describe('an address invited from a picker', () => {
  it('is assigned under the lowercase id its account will have', () => {
    expect(inviteeId('New.Person@Example.com')).toBe(
      'macro|new.person@example.com'
    );
  });

  it('counts as reached only when a send went to that address', () => {
    expect(reachedInvitee(['macro|NEW@example.com'], 'new@Example.com')).toBe(
      true
    );
    expect(reachedInvitee(['macro|other@example.com'], 'new@example.com')).toBe(
      false
    );
    expect(reachedInvitee([], 'new@example.com')).toBe(false);
  });

  it('joins the assignees unless they already name it in any letter case', () => {
    const user = (entity_id: string) =>
      ({ entity_id, entity_type: 'USER' }) as const;
    expect(
      withInvitee([user('macro|old@example.com')], 'New@example.com')
    ).toEqual([user('macro|old@example.com'), user('macro|new@example.com')]);
    expect(
      withInvitee([user('macro|New@Example.com')], 'new@example.com')
    ).toBeUndefined();
  });
});
