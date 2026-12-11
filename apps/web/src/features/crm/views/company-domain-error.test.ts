import { t } from '@app/lib/i18n';
import { CrmGraphqlWriteError } from '@service-storage/graphql-crm-edits';
import { CombinedError } from '@urql/core';
import { expect, it } from 'vitest';
import { domainEditError } from './company-domain-error';

const conflict = (extensions: Record<string, unknown>) =>
  new CrmGraphqlWriteError(
    new CombinedError({
      graphQLErrors: [
        {
          message: 'domain taken',
          extensions: { code: 'CONFLICT', ...extensions },
        },
      ],
    })
  );

it('names the company that has the domain when the caller can see it', () => {
  expect(domainEditError(conflict({ companyName: 'Acme' }), 'add')).toBe(
    t('crm.companyDomainTaken', { company: 'Acme' })
  );
});

// An archived company a member can't open and a teammate's private company
// both come back without a name, and get the answer that fits either.
it('gives the same answer for any company the caller can’t see', () => {
  expect(domainEditError(conflict({}), 'add')).toBe(
    t('crm.companyDomainTakenHidden')
  );
});
