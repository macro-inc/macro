import { t } from '@app/lib/i18n';
import { ThrownResultError } from '@core/util/result';
import { CrmGraphqlWriteError } from '@service-storage/graphql-crm-edits';
import { CombinedError } from '@urql/core';
import { expect, it } from 'vitest';
import { CompanyDomainTakenError } from '../core/company';
import { domainEditError } from './company-domain-error';
import { companyCreationError } from './create-company';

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

it('words a new company refused for its domain as adding the domain is', () => {
  expect(companyCreationError(new CompanyDomainTakenError('Acme'))).toBe(
    t('crm.companyDomainTaken', { company: 'Acme' })
  );
  expect(companyCreationError(new CompanyDomainTakenError(undefined))).toBe(
    t('crm.companyDomainTakenHidden')
  );
});

it('says why a new company’s domain was refused instead of offering a retry', () => {
  expect(
    companyCreationError(
      new ThrownResultError([
        {
          code: 'BAD_REQUEST',
          message:
            'generic email provider domains cannot be added as crm companies',
        },
      ])
    )
  ).toBe(t('crm.companyDomainInvalid'));
});
