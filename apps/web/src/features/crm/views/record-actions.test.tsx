import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import type { TaskCreateOptions } from '../../tasks-view/types';
import { CompanyRecordActions, ContactRecordActions } from './record-actions';

const crm = vi.hoisted(() => ({
  openTaskComposer: vi.fn((_options?: TaskCreateOptions) => {}),
  openEmailComposer: vi.fn(),
  openRecordChat: vi.fn(),
}));

vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({ ...crm, ShareRecord: () => null }),
}));
vi.mock('./copy-link-button', () => ({ CrmCopyLinkButton: () => null }));
vi.mock('./use-crm', () => ({
  useCompanyQuery: () => ({
    company: () => ({
      id: 'company-1',
      name: 'Northwind',
      domains: [],
      hidden: false,
    }),
  }),
  useCompanyContactsQuery: () => ({ contacts: [], isPending: false }),
  useContactQuery: () => ({
    isSuccess: true,
    data: {
      id: 'contact-1',
      name: 'Imani',
      email: 'imani@northwind.example',
      companyId: 'company-1',
    },
  }),
}));

afterEach(() => {
  cleanup();
  crm.openTaskComposer.mockClear();
});

const refs = (options: TaskCreateOptions | undefined, property: string) =>
  (
    options?.composerContext?.initialPropertyValues?.[property] as
      | { refs: { entity_id: string; entity_type: string }[] }
      | undefined
  )?.refs;

it('opens a task about a company with its Companies filled in', () => {
  render(() => <CompanyRecordActions companyId="company-1" />);
  fireEvent.click(screen.getByRole('button', { name: 'Task' }));
  const options = crm.openTaskComposer.mock.calls[0]?.[0];
  expect(refs(options, SYSTEM_PROPERTY_IDS.COMPANIES)).toEqual([
    { entity_id: 'company-1', entity_type: 'COMPANY' },
  ]);
  expect(refs(options, SYSTEM_PROPERTY_IDS.CONTACTS)).toBeUndefined();
});

it('opens a task about a person with the person and their company filled in', () => {
  render(() => <ContactRecordActions contactId="contact-1" />);
  fireEvent.click(screen.getByRole('button', { name: 'Task' }));
  const options = crm.openTaskComposer.mock.calls[0]?.[0];
  expect(refs(options, SYSTEM_PROPERTY_IDS.CONTACTS)).toEqual([
    { entity_id: 'contact-1', entity_type: 'CONTACT' },
  ]);
  expect(refs(options, SYSTEM_PROPERTY_IDS.COMPANIES)).toEqual([
    { entity_id: 'company-1', entity_type: 'COMPANY' },
  ]);
});
