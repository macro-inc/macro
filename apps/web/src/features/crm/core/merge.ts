import { formatLocale, t } from '@app/lib/i18n';
import { match } from 'ts-pattern';

/** The kind of record a merge folds together. */
export type MergeRecordType = 'company' | 'contact';

/** A company or person in a merge, as the review names it. */
export type MergeRecord = {
  id: string;
  name: string;
  /**
   * What the review calls it when another record in the merge shares its
   * name: the name and what tells it apart. Absent when the name is enough.
   */
  label?: string | null;
};

/** How a merge names a record: with what tells it apart, when it needs it. */
export const mergeName = (record: MergeRecord) => record.label ?? record.name;

/** What a finished merge announces: its records as the review named them. */
export function mergedNotice(
  recordType: MergeRecordType,
  survivor: MergeRecord,
  merged: MergeRecord[]
) {
  const names = new Intl.ListFormat(formatLocale(), {
    style: 'long',
    type: 'conjunction',
  }).format(merged.map(mergeName));
  const detail = { count: merged.length, names, name: mergeName(survivor) };
  return match(recordType)
    .with('company', () => ({
      title: t('crm.mergeDone'),
      subtext: t('crm.mergeDoneDetail', detail),
    }))
    .with('contact', () => ({
      title: t('crm.mergePeopleDone'),
      subtext: t('crm.mergePeopleDoneDetail', detail),
    }))
    .exhaustive();
}

/** A record offered for a merge, with what tells duplicates apart. */
export type MergeCandidate = MergeRecord & {
  /**
   * A company's domains, or a person's addresses, the one they're listed by
   * first. A search finds the record by any of them.
   */
  identifiers: string[];
  /** A person's company. */
  company?: string | null;
};

/**
 * A candidate's second line: a person's address and company, or a company's
 * domains. A person shows one address, so their company still fits beside it;
 * a record listed by its address or domain doesn't say it twice.
 */
export function candidateDetail(
  recordType: MergeRecordType,
  candidate: MergeCandidate
): string {
  const identifiers = candidate.identifiers.filter(
    (identifier) => identifier !== candidate.name
  );
  const shown =
    recordType === 'contact' ? identifiers.slice(0, 1) : identifiers;
  return [shown.join(', '), candidate.company]
    .filter((part) => !!part)
    .join(' · ');
}

/**
 * The addresses of someone found by an address they share with the person a
 * merge starts from: the shared one first, which their row shows, then their
 * primary one.
 */
export function sharedAddressFirst(
  primary: string | null | undefined,
  shared: readonly string[]
): string[] {
  return [...new Set([...shared, ...(primary ? [primary] : [])])];
}

/**
 * `ranked` with the records already listed kept in their places and the new
 * ones after them, so rows on screen never move when a later source answers.
 * A record no longer ranked leaves the list; one `same` as listed keeps the
 * listed copy, so its row isn't rebuilt under the pointer.
 */
export function keepListedOrder<T extends { id: string }>(
  listed: readonly T[],
  ranked: readonly T[],
  same: (listed: T, current: T) => boolean = () => false
): T[] {
  const byId = new Map(ranked.map((record) => [record.id, record]));
  const kept = listed.flatMap((record) => {
    const current = byId.get(record.id);
    if (!current) return [];
    return [same(record, current) ? record : current];
  });
  const keptIds = new Set(kept.map((record) => record.id));
  return [...kept, ...ranked.filter((record) => !keptIds.has(record.id))];
}

/** Whether two copies of a candidate list the same way. */
export function sameCandidate(a: MergeCandidate, b: MergeCandidate): boolean {
  return (
    a.id === b.id &&
    a.name === b.name &&
    a.label === b.label &&
    a.company === b.company &&
    a.identifiers.length === b.identifiers.length &&
    a.identifiers.every(
      (identifier, index) => identifier === b.identifiers[index]
    )
  );
}

/** Records of one type that a merge starts from; one means "merge with…". */
export type MergeSelection = {
  recordType: MergeRecordType;
  records: MergeCandidate[];
};

/** Someone under another of the companies with an address already filed here. */
export type MergeSameAddressPerson = {
  contactId: string;
  name?: string | null;
  address: string;
  recordId: string;
  archived: boolean;
};

/** A person merged away from another company than the kept person's. */
export type MergeOtherCompanyPerson = {
  contactId: string;
  name?: string | null;
  companyId: string;
  companyName: string;
  /**
   * What the line saying they leave `companyName` calls them, never told
   * apart by that company. Older servers omit it.
   */
  label?: string | null;
};

/**
 * Why a merge can't go ahead. A block this build doesn't know arrives as
 * `unknown` and reads as a generic refusal instead of failing.
 */
export type MergeBlock =
  | { kind: 'same_address_people'; people: MergeSameAddressPerson[] }
  | { kind: 'different_companies'; people: MergeOtherCompanyPerson[] }
  | { kind: 'unknown' };

/** A team-visible value that differs: the survivor's wins. */
export type MergeConflict = {
  propertyId: string;
  propertyName: string;
  kept: unknown;
  dropped: { recordId: string; value: unknown }[];
};

/**
 * For a people merge, the LinkedIn profiles that differ: the survivor's, else
 * the first merged person's, is kept.
 */
export type MergeLinkedinConflict = {
  kept: string;
  dropped: { recordId: string; url: string }[];
};

/**
 * For a people merge, the roles that differ: the survivor's, else the first
 * merged person's, is kept.
 */
export type MergeRoleConflict = {
  kept: string;
  dropped: { recordId: string; role: string }[];
};

/** The review an admin confirms before merging companies or people. */
export type MergeReview = {
  revision: string;
  survivor: MergeRecord;
  sources: MergeRecord[];
  /**
   * What the record that stays is known by after the merge, its own first:
   * a company's domains, a person's addresses.
   */
  identifiers: string[];
  moves: {
    contacts: number;
    pipelineEntries: number;
    references: number;
    discussionMessages: number;
  };
  /** Pipelines where the record that stays will have several entries. */
  sharedPipelines: { pipelineId: string; name: string; entriesAfter: number }[];
  conflicts: MergeConflict[];
  /** Older servers omit it. */
  linkedinConflict?: MergeLinkedinConflict | null;
  /** Older servers omit it. */
  roleConflict?: MergeRoleConflict | null;
  /**
   * For a people merge, who leaves another company: the person kept stays
   * under theirs. Older servers omit it.
   */
  leavingPeople?: MergeOtherCompanyPerson[] | null;
  emailSync: { survivorSyncs: boolean; keptOut: string[] };
  /** How many teammates' email sharing names a merged record. */
  sharingRules?: { teammates: number; keepFits: boolean } | null;
  blocked?: MergeBlock | null;
  /**
   * For companies whose people share addresses: the people merges this merge
   * runs too, which resolve its `same_address_people` block. A server that
   * can't merge them leaves this out and the block stands.
   */
  peopleMerges?: MergePeopleMerges | null;
};

/** What teammates' email sharing naming a merged record becomes. */
export type MergeSharingChoice = 'keep' | 'stop';

/** A person in a group of people sharing an address across the companies. */
export type MergeGroupedPerson = {
  contactId: string;
  name?: string | null;
  /** The merged company they are filed under. */
  companyId: string;
  addresses: string[];
  archived: boolean;
};

/**
 * Why a group of people can't be merged with their companies. A kind this
 * build doesn't know arrives as `unknown`.
 */
export type MergePeopleGroupBlock =
  | { kind: 'archived_people'; contactIds: string[] }
  | { kind: 'too_many_people'; people: number; max: number }
  | { kind: 'unknown' };

/** What a group's people merge does, as a people merge's own review shows. */
export type MergePeopleReview = Pick<
  MergeReview,
  | 'survivor'
  | 'sources'
  | 'identifiers'
  | 'moves'
  | 'sharedPipelines'
  | 'conflicts'
  | 'linkedinConflict'
  | 'roleConflict'
  | 'sharingRules'
>;

/**
 * People under different companies linked by the addresses they share. The
 * merge makes each group one person, keeping `keep`.
 */
export type MergePeopleGroup = {
  addresses: string[];
  people: MergeGroupedPerson[];
  keep: string;
  /** Absent while the group is blocked. */
  review?: MergePeopleReview | null;
  blocked?: MergePeopleGroupBlock | null;
};

export type MergePeopleMerges = {
  groups: MergePeopleGroup[];
  /** More groups than one merge takes: how many there are, none listed. */
  tooManyGroups?: number | null;
  maxGroups: number;
};

/** A people merge a company merge runs in the same commit. */
export type MergePeopleChoice = {
  survivorId: string;
  sourceIds: string[];
  sharingRules: MergeSharingChoice;
};

/** A group's identity across reviews: its people, whoever it keeps. */
export function peopleGroupKey(group: MergePeopleGroup): string {
  return group.people
    .map((person) => person.contactId)
    .sort()
    .join(',');
}

/**
 * Whom each group keeps, by group key: for every group holding a chosen
 * person, the one the review kept. Choices for groups the records no longer
 * form drop out, so a later review never names two people of one group.
 */
export function keptChoices(
  chosen: Record<string, string>,
  groups: MergePeopleGroup[]
): Record<string, string> {
  const ids = Object.values(chosen);
  return Object.fromEntries(
    groups
      .filter((group) =>
        group.people.some((person) => ids.includes(person.contactId))
      )
      .map((group) => [peopleGroupKey(group), group.keep])
  );
}

/**
 * What each group's merge does with teammates' sharing, by group key, carried
 * to the group now holding its people, so a group that gained or lost someone
 * between reviews keeps its choice. A group formed from several stops sharing
 * when any of them did. Choices for people no group holds drop out.
 */
export function sharingChoices(
  chosen: Record<string, MergeSharingChoice>,
  groups: MergePeopleGroup[]
): Record<string, MergeSharingChoice> {
  const earlier = Object.entries(chosen).map(([key, choice]) => ({
    members: key.split(','),
    choice,
  }));
  return Object.fromEntries(
    groups.flatMap((group) => {
      const ids = group.people.map((person) => person.contactId);
      const carried = earlier
        .filter(({ members }) => members.some((id) => ids.includes(id)))
        .map(({ choice }) => choice);
      if (carried.length === 0) return [];
      const choice: MergeSharingChoice = carried.includes('stop')
        ? 'stop'
        : 'keep';
      return [[peopleGroupKey(group), choice]];
    })
  );
}

/**
 * A new choice of whom a group keeps, replacing any earlier choice of
 * someone in it, whatever group that choice was made under.
 */
export function chooseKept(
  chosen: Record<string, string>,
  group: MergePeopleGroup,
  contactId: string
): Record<string, string> {
  const members = group.people.map((person) => person.contactId);
  return {
    ...Object.fromEntries(
      Object.entries(chosen).filter(([, id]) => !members.includes(id))
    ),
    [peopleGroupKey(group)]: contactId,
  };
}

/**
 * The people merges that resolve a review's block, when every group can
 * merge; otherwise none, and the block stands.
 */
export function resolvingPeopleMerges(
  review: MergeReview
): MergePeopleGroup[] | undefined {
  const merges = review.peopleMerges;
  if (review.blocked?.kind !== 'same_address_people' || !merges) return;
  if (merges.tooManyGroups != null || merges.groups.length === 0) return;
  return merges.groups.every((group) => !group.blocked && group.review)
    ? merges.groups
    : undefined;
}

/** Each group's people merge, keeping its `keep`, as a commit names it. */
export function peopleChoices(
  groups: MergePeopleGroup[],
  sharing: (group: MergePeopleGroup) => MergeSharingChoice
): MergePeopleChoice[] {
  return groups.map((group) => ({
    survivorId: group.keep,
    sourceIds: group.people
      .map((person) => person.contactId)
      .filter((id) => id !== group.keep),
    sharingRules: sharing(group),
  }));
}

/** Why the server refused a review or a commit. */
export type MergeRefusal = {
  /** A server refusal code, or `merge_unconfirmed` when no answer came back. */
  code: string;
  blocked?: MergeBlock | null;
  /** For a record merged since: the record it went into. */
  currentId?: string | null;
};

export type MergeAnswer<T> =
  | { ok: true; value: T }
  | { ok: false; refusal: MergeRefusal };

/** Review and commit merges of one record type. */
export type MergeCommands = {
  review(input: {
    survivorId: string;
    sourceIds: string[];
    /** Whom groups of people sharing an address keep, one id per group. */
    keepPeople?: string[];
  }): Promise<MergeAnswer<MergeReview>>;
  commit(
    input: {
      survivorId: string;
      sourceIds: string[];
      revision: string;
      requestKey: string;
      sharingRules: MergeSharingChoice;
      /** One per group the review listed, merged in the same commit. */
      people?: MergePeopleChoice[];
    },
    /** Called when the merge is held to send later rather than sent now. */
    onHeld?: () => void
  ): Promise<MergeAnswer<{ survivorId: string; mergedIds: string[] }>>;
};

/** The most records one merge takes besides the one that stays. */
export const MAX_MERGE_SOURCES = 10;
