/** Identity of a company or contact, independent of its loaded details. */
export type CrmRecordTarget = { type: 'company' | 'contact'; id: string };
/** Record identity and already-loaded associations for a new task. */
export type CrmTaskRecord =
  | { type: 'company'; id: string }
  | { type: 'contact'; id: string; companyId?: string | null };
/** A company record whose associated items and mail a record tab lists. */
export type CompanyRecordScope = {
  type: 'company';
  id: string;
  domains: string[];
};
/** A contact record whose associated items and mail a record tab lists. */
export type ContactRecordScope = {
  type: 'contact';
  id: string;
  /** Every address of the contact, primary first. */
  emails: string[];
  companyId?: string | null;
};
/** A CRM record whose associated emails, files, tasks and calls a record tab lists. */
export type CrmRecordScope = CompanyRecordScope | ContactRecordScope;

/**
 * Whether two scopes describe the same record. Record views keep their
 * scope while a refetch changes nothing, so tabs keyed on it stay mounted.
 */
export function sameRecordScope(
  a: CrmRecordScope | undefined,
  b: CrmRecordScope | undefined
): boolean {
  if (!a || !b) return a === b;
  if (a.type === 'company' && b.type === 'company') {
    return a.id === b.id && a.domains.join('\n') === b.domains.join('\n');
  }
  if (a.type === 'contact' && b.type === 'contact') {
    return (
      a.id === b.id &&
      a.emails.join('\n') === b.emails.join('\n') &&
      a.companyId === b.companyId
    );
  }
  return false;
}

/** A CRM record shown inside the workspace, with its fallback label. */
export type CrmRecordRef = {
  type: 'company' | 'contact';
  id: string;
  name: string;
};

/** The record a merged company or contact went into. */
export type CrmMergeSurvivor = Pick<CrmRecordRef, 'type' | 'id'>;

/**
 * A record's name in its breadcrumb: its read's name, else the name it was
 * opened with. A failed read with no name to show may mean the record was
 * made private or removed, so the opened-with name goes with it.
 */
export function recordTrailName(
  record: CrmRecordRef,
  read: { name: string | null | undefined; isError: boolean }
): string {
  const generic = record.type === 'company' ? 'Company' : 'Contact';
  return read.name ?? (read.isError ? generic : record.name || generic);
}

/** Tabs of a CRM record, in display order per record type. */
export const COMPANY_SECTIONS = [
  'overview',
  'team',
  'emails',
  'files',
  'tasks',
  'projects',
  'calls',
] as const;
export const CONTACT_SECTIONS = [
  'overview',
  'emails',
  'files',
  'tasks',
  'projects',
  'calls',
] as const;

export type CompanySection = (typeof COMPANY_SECTIONS)[number];
export type ContactSection = (typeof CONTACT_SECTIONS)[number];
export type CrmRecordSection = CompanySection | ContactSection;

/**
 * Information panel order for both records: details, then Properties ahead of
 * References as in the app's other side panels, with the company's own
 * sections between them and References last.
 */
export const RECORD_PANEL_ORDER = {
  details: 10,
  properties: 20,
  lists: 30,
  sharing: 40,
  activity: 45,
  references: 50,
} as const;
