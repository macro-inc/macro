export type PipelineRecordType = 'company' | 'contact';

/** Pipeline identity and sharing are independent of its customizable table. */
export type Pipeline = {
  id: string;
  teamId: string;
  name: string;
  userId: string;
  /** What each row tracks; null for a generic pipeline of free-form rows. */
  recordType: PipelineRecordType | null;
  databaseId: string;
  tableId: string;
  primaryColumnId: string;
  /** Stable host roles; absent while an older server is still serving metadata. */
  commercialFields?: {
    outcome?: string | null;
    money?: { amount: string; currency: string }[];
  };
  /** Team default currency for new monetary entries; USD when omitted by an older server. */
  defaultCurrency?: string;
  sharing: 'private' | 'team';
  grant: 'view' | 'comment' | 'edit' | 'owner';
  createdAt: string;
  trashedAt: string | null;
};

export type NewPipeline = Pick<Pipeline, 'name' | 'recordType' | 'sharing'>;

/** A pipeline whose rows each track a company or contact. */
export type TrackedPipeline = Pipeline & { recordType: PipelineRecordType };

export const isTrackedPipeline = (
  pipeline: Pipeline
): pipeline is TrackedPipeline => pipeline.recordType !== null;

/** The live pipelines whose name contains the search, in list order. */
export function pipelinesMatching(
  pipelines: readonly Pipeline[],
  search: string
): Pipeline[] {
  const term = search.trim().toLocaleLowerCase();
  return pipelines.filter(
    (pipeline) =>
      pipeline.trashedAt === null &&
      pipeline.name.toLocaleLowerCase().includes(term)
  );
}

export const canEditPipeline = (pipeline: Pipeline) =>
  pipeline.grant === 'owner' || pipeline.grant === 'edit';

/** A tracked entry names a record, which a proven CRM denial can't reach. */
export const canAddPipelineEntries = (
  pipeline: Pipeline,
  crmAccessAllowed: boolean
) =>
  canEditPipeline(pipeline) &&
  (!isTrackedPipeline(pipeline) || crmAccessAllowed);

/**
 * A people picker's options with the signed-in user in them, once: added in
 * front when the directory window left them out.
 */
export function includeCurrentUser<T extends { id: string }>(
  users: readonly T[],
  viewer: T | undefined
): T[] {
  if (!viewer || users.some((user) => user.id === viewer.id)) return [...users];
  return [viewer, ...users];
}
