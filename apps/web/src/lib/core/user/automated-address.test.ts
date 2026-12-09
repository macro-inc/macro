import { expect, it } from 'vitest';
import fixtures from '../../../../../../crates/types/primitives/subsequence_match/src/ranking/automated-recipient-fixtures.tsv?raw';
import { isAutomatedAddress, isSuggestedAddress } from './automated-address';

it('matches native automated mailbox eligibility without hiding ordinary addresses', () => {
  for (const line of fixtures.trimEnd().split('\n').slice(1)) {
    const [address, automated] = line.split('\t');
    expect(isAutomatedAddress(address), address).toBe(automated === 'true');
  }
});

it('hides automated addresses until their full address is typed and leaves people alone', () => {
  expect(isSuggestedAddress('alice@example.com', '')).toBe(true);
  expect(isSuggestedAddress('alice@example.com', 'al')).toBe(true);

  expect(isSuggestedAddress('noreply@example.com', '')).toBe(false);
  expect(isSuggestedAddress('noreply@example.com', 'noreply')).toBe(false);
  expect(isSuggestedAddress('noreply@example.com', 'noreply@example')).toBe(
    false
  );
  expect(isSuggestedAddress('notifications@example.com', 'notif')).toBe(false);
  expect(isSuggestedAddress('review@noreply.example.com', '')).toBe(false);
  expect(isSuggestedAddress('review@noreply.example.com', 'review')).toBe(
    false
  );

  expect(isSuggestedAddress('noreply@example.com', 'noreply@example.com')).toBe(
    true
  );
  expect(
    isSuggestedAddress('noreply@example.com', '  NOREPLY@EXAMPLE.COM  ')
  ).toBe(true);
  expect(
    isSuggestedAddress('noreply@example.com', 'MACRO|noreply@example.com')
  ).toBe(true);
  expect(
    isSuggestedAddress(
      'review@noreply.example.com',
      'review@noreply.example.com'
    )
  ).toBe(true);
});
