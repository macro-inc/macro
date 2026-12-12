import { describe, expect, it } from 'vitest';
import { privacyAnswer, privacyChangeFailure } from './record-privacy';

describe('privacyAnswer', () => {
  it('offers both choices on an eligible Team record', () => {
    expect(
      privacyAnswer({
        visibility: 'team',
        eligibility: 'eligible',
        authoring: true,
      })
    ).toEqual({ visibility: 'team', authoring: true });
  });

  it('refuses Just me with the reason the record is not the viewer’s alone', () => {
    expect(
      privacyAnswer({
        visibility: 'team',
        eligibility: 'sharedWithOthers',
        authoring: true,
      })
    ).toMatchObject({ privateRefusal: 'shared_with_others' });
    expect(
      privacyAnswer({
        visibility: 'team',
        eligibility: 'noOwnershipEvidence',
        authoring: true,
      })
    ).toMatchObject({ privateRefusal: 'no_ownership_evidence' });
  });

  it('lets the owner share a private record again', () => {
    const answer = privacyAnswer({
      visibility: 'private',
      eligibility: 'eligible',
      authoring: true,
    });
    expect(answer.teamRefusal).toBeUndefined();
    expect(answer.privateRefusal).toBeUndefined();
  });

  it('leaves a person under a private company to the company', () => {
    expect(
      privacyAnswer({
        visibility: 'private',
        eligibility: 'inherited',
        authoring: true,
      })
    ).toMatchObject({
      visibility: 'private',
      privateRefusal: 'inherited',
      teamRefusal: 'inherited',
    });
  });

  it('carries whether the viewer may change visibility at all', () => {
    expect(
      privacyAnswer({ visibility: 'team', eligibility: null, authoring: false })
    ).toEqual({ visibility: 'team', authoring: false });
  });
});

describe('privacyChangeFailure', () => {
  it('maps each refusal by its code', () => {
    expect(privacyChangeFailure(['shared_with_others'])).toEqual({
      kind: 'refused',
      refusal: 'shared_with_others',
    });
    expect(privacyChangeFailure(['private_records_unavailable'])).toEqual({
      kind: 'unavailable',
    });
    expect(privacyChangeFailure(['record_busy'])).toEqual({ kind: 'busy' });
    expect(
      privacyChangeFailure(['private_records_availability_unknown'])
    ).toEqual({ kind: 'unchecked' });
    expect(privacyChangeFailure(['NOT_FOUND'])).toEqual({ kind: 'missing' });
    expect(privacyChangeFailure(['UNAUTHORIZED'])).toEqual({
      kind: 'missing',
    });
  });

  it('treats any other failure as unexplained', () => {
    expect(privacyChangeFailure(['SERVER_ERROR'])).toEqual({ kind: 'failed' });
    expect(privacyChangeFailure([])).toEqual({ kind: 'failed' });
  });
});
