import { describe, expect, it } from 'vitest';
import { englishRemovalWords, removalNotice } from './removal';

describe('removalNotice', () => {
  it('says whether the app still holds access', () => {
    const words = englishRemovalWords('Linear');
    expect(removalNotice({ revocation: 'revoked' }, words)).toEqual({
      tone: 'success',
      message: 'Access revoked at Linear',
    });
    expect(removalNotice({ revocation: 'notRevocable' }, words)).toEqual({
      tone: 'alert',
      message: "Macro deleted its copy; revoke access in Linear's settings",
    });
    expect(removalNotice({ revocation: 'failed' }, words)).toEqual({
      tone: 'alert',
      message: "Couldn't revoke at Linear; revoke it there",
    });
  });
});
