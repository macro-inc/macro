import { expect, it } from 'vitest';
import type { EmailPolicyAudit } from '../core/email-policy';
import { policyAction } from './email-policy-rules';

const merged = (details: unknown): EmailPolicyAudit['entry'] => ({
  action: 'records_merged',
  actor_kind: 'system',
  event_id: 'event-1',
  details,
});

it('says which records a merge in the sharing history merged', () => {
  expect(policyAction(merged({ record_type: 'company' }))).toBe(
    'Companies merged'
  );
  expect(policyAction(merged({ record_type: 'contact' }))).toBe(
    'People merged'
  );
  // Entries written before merges recorded their records were companies.
  expect(policyAction(merged({ merge_id: 'merge-1' }))).toBe(
    'Companies merged'
  );
  expect(policyAction(merged(null))).toBe('Companies merged');
});
