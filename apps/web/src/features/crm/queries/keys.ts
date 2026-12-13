import { createQueryKeys } from '@lukemorales/query-key-factory';

export const crmKeys = createQueryKeys('crm', {
  emailPolicy: (scope: string | undefined) => [scope],
  emailPolicyHistory: (scope: string | undefined, before?: string) => [
    scope,
    before,
  ],
  emailPolicyRevision: (scope: string | undefined, revision: number) => [
    scope,
    revision,
  ],
  emailPolicyPreview: (scope: string | undefined) => [scope],
  emailPolicyCorrespondents: (scope: string | undefined) => [scope],
  emailPrivacy: (teamId: string | undefined, userId: string | undefined) => [
    teamId,
    userId,
  ],
  excludedEmailThreads: (
    teamId: string | undefined,
    userId: string | undefined,
    session: number | undefined,
    after: string | undefined,
    threadId?: string
  ) => [teamId, userId, session, after, threadId],
  emailConsent: (
    teamId: string | undefined,
    userId: string | undefined,
    session: number | undefined
  ) => [teamId, userId, session],
  // One `/saved_views` read serves CRM lists and personal views.
  savedViews: null,
  // The live list; its `trashed` context holds the viewer's own trashed
  // pipelines, so whatever reads the live list again reads that one too.
  pipelines: (teamId: string | undefined) => ({
    queryKey: [teamId],
    contextQueries: { trashed: null },
  }),
  pipelineTable: (id: string) => [id],
  // The table rows are mapped through; apart from `pipelineTable`, which view
  // writes patch optimistically.
  pipelineSchema: (id: string) => [id],
  stageRequirements: (id: string) => [id],
  pipelinePositions: (id: string, viewId: string | undefined) => [id, viewId],
  pipelineRows: (id: string) => [id],
  // A record's name as one pipeline shows it, never shared with other surfaces.
  pipelineRecordPreview: (pipelineId: string, recordId: string) => [
    pipelineId,
    recordId,
  ],
  company: (companyId: string) => [companyId],
  companyByDomain: (account: string | undefined, domain: string) => [
    account,
    domain,
  ],
  // A company's Team list pages; the archive state and search follow the id.
  companyContacts: (companyId: string) => [companyId],
  contact: (contactId: string) => [contactId],
  // Read only by the open Team / Just me control.
  recordPrivacy: (kind: 'company' | 'contact', id: string) => [kind, id],
  contactByEmail: (teamId: string, email: string) => [teamId, email],
  contactsSharingAddresses: (contactId: string) => [contactId],
  quickAccessContacts: null,
  sharedMailboxes: (teamId: string | undefined) => [teamId],
  trash: (teamId: string | undefined, userId: string | undefined) => [
    teamId,
    userId,
  ],
  trashRemoval: (
    teamId: string | undefined,
    userId: string | undefined,
    removalId: string | undefined
  ) => [teamId, userId, removalId],
});
