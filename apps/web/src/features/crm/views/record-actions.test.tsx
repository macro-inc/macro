import type { CrmCompanyEntity } from '@entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import type { TaskCreateOptions } from '../../tasks-view/types';
import type { CrmContact } from '../core/contact';
import { CompanyHeadingActions, ContactHeadingActions } from './record-actions';

const crm = vi.hoisted(() => ({
  openTaskComposer: vi.fn((_options?: TaskCreateOptions) => {}),
  openEmailComposer: vi.fn(),
}));

vi.mock('../context/crm-context', () => ({ useCrmContext: () => crm }));
vi.mock('./use-crm', () => ({
  useCompanyContactsQuery: () => ({
    contacts: [
      { email: 'imani@northwind.example' },
      { email: ' ' },
      { email: 'imani@northwind.example' },
      { email: 'theo@northwind.example' },
    ],
    isPending: false,
  }),
}));

const COMPANY = {
  id: 'company-1',
  name: 'Northwind',
  domains: [],
} as unknown as CrmCompanyEntity;
const CONTACT = {
  id: 'contact-1',
  name: 'Imani',
  email: 'imani@northwind.example',
  companyId: 'company-1',
} as unknown as CrmContact;

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const refs = (options: TaskCreateOptions | undefined, property: string) =>
  (
    options?.composerContext?.initialPropertyValues?.[property] as
      | { refs: { entity_id: string; entity_type: string }[] }
      | undefined
  )?.refs;

it('opens a task about a company with its Companies filled in', () => {
  render(() => <CompanyHeadingActions company={COMPANY} />);
  fireEvent.click(screen.getByRole('button', { name: 'Task' }));
  const options = crm.openTaskComposer.mock.calls[0]?.[0];
  expect(refs(options, SYSTEM_PROPERTY_IDS.COMPANIES)).toEqual([
    { entity_id: 'company-1', entity_type: 'COMPANY' },
  ]);
  expect(refs(options, SYSTEM_PROPERTY_IDS.CONTACTS)).toBeUndefined();
});

it('opens a task about a person with the person and their company filled in', () => {
  render(() => <ContactHeadingActions contact={CONTACT} />);
  fireEvent.click(screen.getByRole('button', { name: 'Task' }));
  const options = crm.openTaskComposer.mock.calls[0]?.[0];
  expect(refs(options, SYSTEM_PROPERTY_IDS.CONTACTS)).toEqual([
    { entity_id: 'contact-1', entity_type: 'CONTACT' },
  ]);
  expect(refs(options, SYSTEM_PROPERTY_IDS.COMPANIES)).toEqual([
    { entity_id: 'company-1', entity_type: 'COMPANY' },
  ]);
});

it("emails a company's team once each, skipping people without an address", () => {
  render(() => <CompanyHeadingActions company={COMPANY} />);
  fireEvent.click(screen.getByRole('button', { name: 'Email' }));
  expect(crm.openEmailComposer).toHaveBeenCalledWith([
    'imani@northwind.example',
    'theo@northwind.example',
  ]);
});

it('emails a person at their address', () => {
  render(() => <ContactHeadingActions contact={CONTACT} />);
  fireEvent.click(screen.getByRole('button', { name: 'Email' }));
  expect(crm.openEmailComposer).toHaveBeenCalledWith([
    'imani@northwind.example',
  ]);
});
