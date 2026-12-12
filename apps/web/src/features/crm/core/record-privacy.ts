import { match } from 'ts-pattern';

/** Who sees a CRM record: everyone on the team with CRM, or only its owner. */
export type RecordPrivacy = 'team' | 'private';

export type RecordPrivacyKind = 'company' | 'contact';

/** Why a record can't change to the other visibility, naming no one else. */
export type PrivacyRefusal =
  | 'inherited'
  | 'shared_with_others'
  | 'no_ownership_evidence';

/** A record's visibility as its control offers it. */
export type RecordPrivacyAnswer = {
  visibility: RecordPrivacy;
  /** Why Just me can't be chosen; undefined when it can or already is. */
  privateRefusal?: PrivacyRefusal;
  /** Why Team can't be chosen; undefined when it can or already is. */
  teamRefusal?: PrivacyRefusal;
  /** Whether the viewer may change who sees records at all. */
  authoring: boolean;
};

/** The server's visibility read, as the generated client types it. */
export type RecordPrivacyResponse = {
  visibility: RecordPrivacy;
  eligibility?: string | null;
  authoring: boolean;
};

/** Why a change of who sees a record didn't happen. */
export type PrivacyChangeFailure =
  | { kind: 'refused'; refusal: PrivacyRefusal }
  /** Private records are off for the viewer. */
  | { kind: 'unavailable' }
  /** Another change held the team's privacy lock. */
  | { kind: 'busy' }
  /** Whether private records are on for the viewer couldn't be read. */
  | { kind: 'unchecked' }
  /** The record is gone, or no longer the viewer's to see. */
  | { kind: 'missing' }
  | { kind: 'failed' };

function eligibilityRefusal(
  eligibility: string | null | undefined
): PrivacyRefusal | undefined {
  return match(eligibility)
    .with('inherited', () => 'inherited' as const)
    .with('sharedWithOthers', () => 'shared_with_others' as const)
    .with('noOwnershipEvidence', () => 'no_ownership_evidence' as const)
    .otherwise(() => undefined);
}

/**
 * What the control offers. A person under a private company follows it, so
 * neither choice is theirs to make; otherwise only Just me can be refused,
 * since a private record's only reader is the owner who can share it again.
 */
export function privacyAnswer(
  response: RecordPrivacyResponse
): RecordPrivacyAnswer {
  const refusal = eligibilityRefusal(response.eligibility);
  const answer: RecordPrivacyAnswer = {
    visibility: response.visibility,
    authoring: response.authoring,
  };
  if (refusal === 'inherited')
    return { ...answer, privateRefusal: refusal, teamRefusal: refusal };
  if (response.visibility === 'team' && refusal)
    return { ...answer, privateRefusal: refusal };
  return answer;
}

/** A failed change's cause, from the codes its request failed with. */
export function privacyChangeFailure(
  codes: readonly string[]
): PrivacyChangeFailure {
  for (const code of codes) {
    const failure = match(code)
      .returnType<PrivacyChangeFailure | undefined>()
      .with(
        'inherited',
        'shared_with_others',
        'no_ownership_evidence',
        (refusal) => ({
          kind: 'refused',
          refusal,
        })
      )
      .with('private_records_unavailable', () => ({ kind: 'unavailable' }))
      .with('record_busy', () => ({ kind: 'busy' }))
      .with('private_records_availability_unknown', () => ({
        kind: 'unchecked',
      }))
      .with('NOT_FOUND', 'UNAUTHORIZED', () => ({ kind: 'missing' }))
      .otherwise(() => undefined);
    if (failure) return failure;
  }
  return { kind: 'failed' };
}
