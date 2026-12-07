import { describe, expect, it } from 'vitest';
import { removalNotice } from './removal';

describe('removalNotice', () => {
  it('says whether the app still holds access', () => {
    expect(removalNotice('Linear', { revocation: 'revoked' })).toEqual({
      tone: 'success',
      message: 'Access revoked at Linear',
    });
    expect(removalNotice('Linear', { revocation: 'notRevocable' })).toEqual({
      tone: 'alert',
      message: "Macro deleted its copy; revoke access in Linear's settings",
    });
    expect(removalNotice('Linear', { revocation: 'failed' })).toEqual({
      tone: 'alert',
      message: "Couldn't revoke at Linear; revoke it there",
    });
  });
});
