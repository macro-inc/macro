import { quickAccessMemberAddresses } from '@core/context/quickAccess/entity-search';
import { emailToMacroId } from '@core/user/macroId';
import { deepEqual } from '@core/util/compareUtils';
import { frecencyBoost } from '@core/util/frecency';
import {
  createFreshSearch,
  NAME_MATCH_RANKING,
  NAME_STARTS_WITH_QUERY_RANK,
} from '@core/util/freshSort';
import { ANY_SCRIPT_FUZZY_OPTIONS } from '@core/util/fuzzy';
import {
  nameQuery,
  normalizeNameText,
  startsWordsOf,
} from '@core/util/name-match-score';
import { preservePersonOrder } from '@core/util/ordered-window';
import { crmContactEmailKey } from '@entity/types/entity';
import uFuzzy from '@leeoniya/ufuzzy';
import { match } from 'ts-pattern';
import { directMessageRecipient } from './contact-items';
import type { CommandMenuItem } from './useCommandItems';

// Command keyword eligibility is not a database-person lookup. Keep its existing
// matcher for commands and ordinary entities; personal windows retain core order.
const COMMAND_MATCHER = new uFuzzy(ANY_SCRIPT_FUZZY_OPTIONS);

/** The label a row shows; its search text can add emails, aliases, or command keywords. */
function displayName(item: CommandMenuItem): string {
  return match(item)
    .with({ kind: 'entity' }, { kind: 'user' }, (row) => row.data.name)
    .with({ kind: 'command' }, ({ data }) =>
      typeof data.description === 'function'
        ? data.description()
        : data.description
    )
    .with(
      { kind: 'search' },
      { kind: 'ask-ai' },
      { kind: 'new-project' },
      (row) => row.searchText
    )
    .exhaustive();
}

/**
 * Queries up to this many characters are short. The menu lists its best
 * commands first for them, and three letters are often a verb that starts
 * other commands ("set", "add").
 */
export const SHORT_QUERY_LENGTH = 3;

/**
 * A command's label is a verb and what it acts on ("Go to Settings", "Change
 * theme"), and people type the latter. A query from a later word to the end
 * of the label names the command after it, as does a query longer than short
 * that reaches into its last word ("sett" for "Go to Settings"): it ranks
 * under exact names and above names that only start with the query. Any
 * other later word starting with the query ranks with names starting with it.
 */
function commandNameRank(label: string, term: string): number {
  if (!term) return 0;
  const name = normalizeNameText(label);
  const at = name.lastIndexOf(` ${term}`);
  if (at < 0) return 0;
  const end = at + 1 + term.length;
  if (end === name.length) return 2;
  const intoLastWord = end > name.lastIndexOf(' ') + 1;
  return intoLastWord && term.length > SHORT_QUERY_LENGTH ? 2 : 1;
}

/**
 * A command's keywords of several words are other names for its action
 * ("sign out" for Logout). A query that is one of them in full ranks the
 * command with names starting with the query, above names that only contain
 * its words. A one-word keyword ("make", "note") only helps find the command.
 */
function commandKeywordRank(
  keywords: readonly string[] | undefined,
  term: string
): number {
  if (!term.includes(' ') || !keywords) return 0;
  return keywords.some((keyword) => normalizeNameText(keyword) === term)
    ? NAME_STARTS_WITH_QUERY_RANK
    : 0;
}

/** The verbs every create command lists as keywords for "Create". */
const CREATE_VERBS: ReadonlySet<string> = new Set(['new', 'make', 'add']);

/**
 * A query of a create verb the command lists followed by later words of its
 * label ("new task" for Create task) names the command as those words alone
 * would. Other one-word keywords are nouns ("survey", "video") that only help
 * find the command.
 */
function commandVerbKeywordRank(
  label: string,
  keywords: readonly string[] | undefined,
  term: string
): number {
  const space = term.indexOf(' ');
  if (!keywords || space < 0) return 0;
  const verb = term.slice(0, space);
  if (!CREATE_VERBS.has(verb) || !keywords.includes(verb)) return 0;
  return commandNameRank(label, term.slice(space + 1));
}

function compareRecency(left: CommandMenuItem, right: CommandMenuItem) {
  return (
    right.sortTimestamp - left.sortTimestamp || left.id.localeCompare(right.id)
  );
}

function isPeopleItem(item: CommandMenuItem) {
  return (
    item.bucket === 'dm' ||
    item.bucket === 'person' ||
    item.bucket === 'crm_contact'
  );
}

/** Within each run of adjacent people in one relationship group, Macro users
 * and DMs lead CRM contacts. Each keeps its order, and no person moves past
 * another result or into a better group. */
function prioritizeInternalPeople<T extends CommandMenuItem>(
  items: T[],
  groupOf: (item: T) => number | undefined
): T[] {
  const ordered: T[] = [];
  let run: T[] = [];
  let runGroup: number | undefined;
  const flushRun = () => {
    if (run.length === 0) return;
    ordered.push(
      ...run.filter((item) => item.bucket !== 'crm_contact'),
      ...run.filter((item) => item.bucket === 'crm_contact')
    );
    run = [];
  };

  for (const item of items) {
    if (!isPeopleItem(item)) {
      flushRun();
      ordered.push(item);
      continue;
    }

    const group = groupOf(item);
    if (group !== runGroup) flushRun();
    runGroup = group;
    run.push(item);
  }
  flushRun();
  return ordered;
}

function isMacroPerson(item: CommandMenuItem) {
  return item.bucket === 'dm' || item.bucket === 'person';
}

/** The viewer's team, which decides who is outside it. */
type TeamScope = {
  /** Members of the viewer's team. While the roster loads, or when the
   * viewer has no team, it is empty and nobody is outside the team. */
  teammateIds?: ReadonlySet<string>;
  viewerId?: string;
};

/** A row that stands for one person: a person, a CRM contact, or a
 * one-to-one DM. Group DMs are conversations, like channels. */
function isPersonRow(item: CommandMenuItem, viewerId: string | undefined) {
  return (
    item.kind === 'user' ||
    item.bucket === 'crm_contact' ||
    directMessageRecipient(item, viewerId) !== undefined
  );
}

/** The Macro user a person row stands for: the person, the user a CRM
 * contact's email names, or the other person in a one-to-one DM. */
function rowPersonId(item: CommandMenuItem, viewerId: string | undefined) {
  if (item.kind === 'user') return item.id;
  if (item.kind === 'entity' && item.data.type === 'crm_contact') {
    const email = item.data.email;
    return email ? emailToMacroId(crmContactEmailKey(email)) : undefined;
  }
  return directMessageRecipient(item, viewerId);
}

function isTeammateRow(item: CommandMenuItem, team: TeamScope) {
  if (!team.teammateIds?.size) return false;
  const person = rowPersonId(item, team.viewerId);
  return person !== undefined && team.teammateIds.has(person);
}

/** A person row for someone outside the viewer's team: an email contact, a
 * CRM contact, a Macro user from elsewhere, or a one-to-one DM with them. */
function isOutsidePerson(item: CommandMenuItem, team: TeamScope) {
  if (!team.teammateIds?.size) return false;
  return isPersonRow(item, team.viewerId) && !isTeammateRow(item, team);
}

/**
 * Whether the query is exactly one of the names or the email address a row
 * is known by. It counts only for an email address or a name of two or more
 * words: a single word is usually a first name, which many people share.
 */
function isNamedExactly(item: CommandMenuItem, term: string) {
  if (!term.includes('@') && !term.includes(' ')) return false;
  return item.searchText
    .split('|')
    .some((name) => normalizeNameText(name) === term);
}

/** With no query, rows keep their order, except that people outside the
 * viewer's team follow the team's rows and the commands the viewer used
 * among them. The command catalog that ends the list stays last, so these
 * people are not buried under it. */
export function listOutsidePeopleLast<T extends CommandMenuItem>(
  items: T[],
  team: TeamScope
): T[] {
  const outside = (item: T) => isOutsidePerson(item, team);
  const teamRows = items.filter((item) => !outside(item));
  // The catalog starts at the first never-used command after the team's last
  // other row. Go To commands are listed after the others, so the used ones
  // that follow it stay in it, below these people, as they sit below every
  // recent row without them.
  const lastOther = teamRows.findLastIndex((item) => item.kind !== 'command');
  const catalogStart = teamRows.findIndex(
    (item, index) => index > lastOther && !(item.sortTimestamp > 0)
  );
  const at = catalogStart === -1 ? teamRows.length : catalogStart;
  return [
    ...teamRows.slice(0, at),
    ...items.filter(outside),
    ...teamRows.slice(at),
  ];
}

/** Caches a per-row answer for one ranking pass; the sort asks each row
 * many times. */
function perRow<T extends object>(test: (item: T) => boolean) {
  const answers = new Map<T, boolean>();
  return (item: T) => {
    const known = answers.get(item);
    if (known !== undefined) return known;
    const answer = test(item);
    answers.set(item, answer);
    return answer;
  };
}

/** Whether the viewer has a direct message with this person, as the people
 * window decides it: a DM row, or a person with an interaction time, which
 * comes only from DMs. CRM contacts are email correspondents and never count. */
function hasDirectMessage(item: CommandMenuItem) {
  if (item.bucket === 'dm') return true;
  if (item.kind !== 'user') return false;

  const interaction = item.timestamps.lastInteraction;
  return interaction != null && new Date(interaction).getTime() > 0;
}

/**
 * Sources republish their lists on cache refreshes and page reads, often with
 * new objects that hold the same data. Rows that are the same object or hold
 * equal data rank the same, so such a list needs no new ranking. Commands
 * carry handlers and are compared by identity only.
 */
export function sameRankInput(
  previous: readonly CommandMenuItem[],
  next: readonly CommandMenuItem[]
): boolean {
  if (previous.length !== next.length) return false;

  return previous.every((item, index) => {
    const other = next[index];
    if (item === other) return true;
    if (item.kind === 'command' || other.kind === 'command') return false;
    return deepEqual(item, other);
  });
}

/** Rank cached and local candidates together using the command menu's rules. */
export function rankCommandSearchItems<T extends CommandMenuItem>(
  items: T[],
  query: string,
  options: {
    preserveAdditionalEntityMatches: boolean;
    /** Rows a server search already matched, kept even when the menu's
     * fuzzy matcher would not match them. */
    preservedIds?: ReadonlySet<string>;
    /** Members of the viewer's team. Their people rows and one-to-one
     * conversations lead other rows that match equally well, and people
     * outside the team follow every row from it that matches by name. */
    teammateIds?: ReadonlySet<string>;
    viewerId?: string;
    /** A row's frecency from the viewer's recorded opens (0 for none). It
     * lifts rows opened often among equally good name matches; it never
     * moves a row past a better name match. */
    visitScore?: (id: string) => number;
  }
): T[] {
  // Prepared once: each row would otherwise normalize the query again.
  const prepared = nameQuery(query);
  const term = prepared.term;
  const visitScore = options.visitScore;
  const search = createFreshSearch<T>({
    config: {
      ...NAME_MATCH_RANKING,
      useViewedAt: true,
      channelBoost: 3,
      dmBoost: 1.8,
      fuzzyWeight: 0.7,
      timeWeight: 0.7,
      minFuzzyThreshold: 0.1,
      commaSeparatedChannelMatch: true,
      unbrokenTermsOnly: true,
      boostFn: visitScore && ((item) => frecencyBoost(visitScore(item.id))),
    },
    getName: (item) => item.searchText,
    getDisplayName: displayName,
    isChannelItem: (item) => item.bucket === 'channel' || item.bucket === 'dm',
    isDmItem: (item) => item.bucket === 'dm',
    isPersonItem: (item) => item.bucket === 'dm' || item.bucket === 'person',
    getTimestamp: (item) => item.timestamps,
    getMemberAddresses: (item) =>
      item.kind === 'entity'
        ? quickAccessMemberAddresses(item, options.viewerId)
        : [],
  });

  const commands = items.filter((item) => item.kind === 'command');
  const commandMatches = new Set(
    (
      COMMAND_MATCHER.filter(
        commands.map((item) => item.searchText),
        query
      ) ?? []
    ).map((index) => commands[index].id)
  );
  const eligible = items.filter(
    (item) => item.kind !== 'command' || commandMatches.has(item.id)
  );
  const team: TeamScope = {
    teammateIds: options.teammateIds,
    viewerId: options.viewerId,
  };
  const withTeammate = perRow<CommandMenuItem>((item) =>
    isTeammateRow(item, team)
  );
  const outsidePerson = perRow<CommandMenuItem>((item) =>
    isOutsidePerson(item, team)
  );
  // Someone outside the team whose email address or full name the query
  // spells out is the person the viewer is looking for: they rank among the
  // team's results as a stranger, after every row a stranger follows there,
  // even when the viewer messages them.
  const namedOutsider = perRow<CommandMenuItem>(
    (item) => outsidePerson(item) && isNamedExactly(item, term)
  );
  const outside = (item: CommandMenuItem) =>
    outsidePerson(item) && !namedOutsider(item);
  // Whether every typed word is in the row's own name: a person's names and
  // addresses, a one-to-one DM's person, a company's name and domains, any
  // other row's title. Commands and the menu's own rows are matched by their
  // keywords and the query itself.
  const ownName = (item: CommandMenuItem) => {
    if (
      item.kind === 'entity' &&
      directMessageRecipient(item, options.viewerId)
    )
      return [
        item.searchText,
        ...quickAccessMemberAddresses(item, options.viewerId),
      ].join(' ');
    if (
      isPeopleItem(item) ||
      item.kind === 'user' ||
      item.bucket === 'crm_company'
    )
      return item.searchText;
    return displayName(item);
  };
  const ownNameMatch = perRow<CommandMenuItem>((item) => {
    if (item.kind !== 'entity' && item.kind !== 'user') return true;
    const name = normalizeNameText(ownName(item));
    const missing = prepared.parts.filter((part) => !name.includes(part));
    if (!missing.length) return true;
    // Typed without its spaces, `userzero` names User Zero.
    const words = name.split(/[^\p{Alphabetic}\p{Number}]+/u).filter(Boolean);
    const joined = words.map((_, at) => words.slice(at).join(''));
    return missing.every((part) =>
      joined.some((rest) => rest.startsWith(part))
    );
  });
  // People the viewer never talked to (no teammate and no direct message),
  // and those exactly named people outside the team.
  const isStranger = perRow<CommandMenuItem>(
    (item) =>
      namedOutsider(item) ||
      (isPeopleItem(item) && !withTeammate(item) && !hasDirectMessage(item))
  );
  // Among names with a word starting with each typed term, the viewer's own
  // results and people they know come first, then strangers, however exactly
  // a stranger's name matches. Names that only contain the query follow,
  // strangers last in each tier. People outside the team follow all of that,
  // in the same groups among themselves.
  const relationshipGroup = (
    item: CommandMenuItem,
    nameMatchRank: number,
    stranger: boolean
  ) => {
    const teamOffset = outside(item) ? 0 : 3;
    const startsWords =
      nameMatchRank >= NAME_STARTS_WITH_QUERY_RANK ||
      startsWordsOf(displayName(item), prepared);
    if (!startsWords) return teamOffset;
    return teamOffset + (stranger ? 1 : 2);
  };
  // Match quality decides next. Among equally good matches, teammates and
  // conversations with them lead, then other Macro users and DMs, then
  // documents and channels.
  const scored = search(eligible, query)
    .map((result) => {
      const nameMatchRank =
        result.item.kind === 'command'
          ? Math.max(
              result.nameMatchRank,
              commandNameRank(displayName(result.item), term),
              commandKeywordRank(result.item.data.keywords, term),
              commandVerbKeywordRank(
                displayName(result.item),
                result.item.data.keywords,
                term
              )
            )
          : result.nameMatchRank;
      const stranger = isStranger(result.item);
      return {
        ...result,
        nameMatchRank,
        stranger,
        group: relationshipGroup(result.item, nameMatchRank, stranger),
      };
    })
    .sort(
      (left, right) =>
        right.group - left.group ||
        right.nameMatchRank - left.nameMatchRank ||
        Number(left.stranger) - Number(right.stranger) ||
        Number(withTeammate(right.item)) - Number(withTeammate(left.item)) ||
        Number(isMacroPerson(right.item)) - Number(isMacroPerson(left.item)) ||
        right.combinedScore - left.combinedScore ||
        compareRecency(left.item, right.item)
    );
  const ranked = scored.map(({ item }) => item);
  // People keep their window order only among equally good name matches, so
  // a recent weak match cannot take the slot an exact name earned.
  const nameRanks = new Map(
    scored.map(({ item, nameMatchRank }) => [item.id, nameMatchRank])
  );
  const groups = new Map(scored.map(({ item, group }) => [item.id, group]));
  // Rows only a server search matched have no group; people outside the team
  // among them still never share one with the team's.
  const groupOf = (item: T) => groups.get(item.id) ?? (outside(item) ? -1 : -2);
  // Window order holds among people in the same group who match equally well
  // and are equally close to the viewer, so a teammate or someone the viewer
  // messages keeps the lead the sort gave them.
  const closeness = (item: T) => {
    if (withTeammate(item)) return 'teammate';
    return isStranger(item) ? 'stranger' : 'known';
  };
  const tiers = new Map<string, number>();
  const nameRank = (item: T) => {
    const rank = nameRanks.get(item.id);
    const key =
      rank === undefined
        ? `unranked:${groupOf(item)}`
        : `${groupOf(item)}:${rank}:${closeness(item)}`;
    const tier = tiers.get(key) ?? tiers.size;
    tiers.set(key, tier);
    return tier;
  };
  const preserved = (item: CommandMenuItem) =>
    options.preservedIds?.has(item.id) ||
    (options.preserveAdditionalEntityMatches && item.kind === 'entity');
  // Cache and server search match some rows the menu's matcher does not.
  // Keep these additional matches reachable after every name match, people
  // outside the team's included, and people outside the team after the
  // team's additional matches too.
  const matchedIds = new Set(ranked.map((item) => item.id));
  const additional =
    options.preserveAdditionalEntityMatches || options.preservedIds?.size
      ? items
          .filter((item) => preserved(item) && !matchedIds.has(item.id))
          .sort(compareRecency)
      : [];
  const listed = [...ranked, ...additional];
  // Each side keeps its window order on its own, so a person the window
  // holds but the ranking left out stays on their side of the team.
  const side = (isOutside: boolean) =>
    preservePersonOrder(
      prioritizeInternalPeople(
        listed.filter((item) => outside(item) === isOutside),
        groupOf
      ),
      items.filter((item) => outside(item) === isOutside),
      nameRank
    );
  // Each side lists its name matches, then the rest: rows only the cache or
  // the server matched, and rows the menu matched through other text (a
  // mail's sender, a channel's members) or by letters spread across a name.
  // People the window holds but the ranking left out stay where that side
  // put them: with the row they follow, or with the rest when it lists no
  // window person.
  const additionalIds = new Set(additional.map((item) => item.id));
  const leftOut = (item: T) =>
    !matchedIds.has(item.id) && !additionalIds.has(item.id);
  const split = (rows: T[]): [T[], T[]] => {
    const anchored = rows.some(
      (item) =>
        'personOrder' in item &&
        item.personOrder !== undefined &&
        !leftOut(item)
    );
    const named: T[] = [];
    const rest: T[] = [];
    let previousNamed = false;
    for (const item of rows) {
      const isNamed: boolean = leftOut(item)
        ? anchored && previousNamed
        : matchedIds.has(item.id) && ownNameMatch(item);
      (isNamed ? named : rest).push(item);
      previousNamed = isNamed;
    }
    return [named, rest];
  };
  const [teamNamed, teamRest] = split(side(false));
  const [outsideNamed, outsideRest] = split(side(true));
  return [...teamNamed, ...outsideNamed, ...teamRest, ...outsideRest];
}
