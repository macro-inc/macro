import {
  ACTION_CATEGORY_ORDER,
  type Action,
  type ActionCategory,
} from './types';

/** A command in the menu, with its place in the arrow-key order. */
export type SlashMenuEntry = { action: Action; index: number };

/** A labelled run of commands: one section, or all matches of a filter. */
export type SlashMenuGroup = {
  heading: { kind: 'section'; category: ActionCategory } | { kind: 'results' };
  entries: SlashMenuEntry[];
};

export type SlashMenuList = {
  groups: SlashMenuGroup[];
  /** The commands in the order the arrow keys walk them. */
  items: Action[];
};

/** Orders actions by section, keeping their listed order inside each one. */
export function sortBySection(actions: readonly Action[]): Action[] {
  const rank = (action: Action) =>
    ACTION_CATEGORY_ORDER.indexOf(action.category);
  return actions
    .map((action, i) => ({ action, i }))
    .sort((a, b) => rank(a.action) - rank(b.action) || a.i - b.i)
    .map(({ action }) => action);
}

function words(text: string): string[] {
  return text
    .toLowerCase()
    .split(/[\s\-_/.]+/)
    .filter((word) => word.length > 0);
}

/** Whether `query` starts at the `from`-th or a later word of `text`. */
function startsAtWord(text: string, query: string, from: number): boolean {
  const all = words(text);
  for (let i = from; i < all.length; i++) {
    if (all.slice(i).join(' ').startsWith(query)) return true;
  }
  return false;
}

const NAME_START = 0;
const NAME_WORD = 1;
const KEYWORD = 2;

/**
 * How well an action matches a typed query, lower first, or undefined when
 * it does not. A match is the query at the start of a word: of the name
 * (best), of a later word in the name, or of a word in a keyword. Text inside
 * a word never matches, so "table" leaves out "executable" and "editable".
 */
export function matchRank(action: Action, query: string): number | undefined {
  const q = words(query).join(' ');
  // Only separators ("-", ".") name no word, so nothing matches them.
  if (q.length === 0) return undefined;
  if (words(action.name).join(' ').startsWith(q)) return NAME_START;
  if (startsAtWord(action.name, q, 1)) return NAME_WORD;
  if (action.keywords.some((keyword) => startsAtWord(keyword, q, 0))) {
    return KEYWORD;
  }
  return undefined;
}

/**
 * The groups of the slash menu for `actions` (already in section order). With
 * no query, each section with a command is a group under its label. With one,
 * the matches form one Results group, best match first; ties keep their order.
 */
export function slashMenuList(
  actions: readonly Action[],
  query: string
): SlashMenuList {
  const items: Action[] = [];
  const entriesOf = (members: Action[]) =>
    members.map((action) => {
      items.push(action);
      return { action, index: items.length - 1 };
    });

  if (query.trim().length === 0) {
    const groups = ACTION_CATEGORY_ORDER.flatMap((category) => {
      const members = actions.filter((action) => action.category === category);
      if (members.length === 0) return [];
      return [
        {
          heading: { kind: 'section' as const, category },
          entries: entriesOf(members),
        },
      ];
    });
    return { groups, items };
  }

  const matches = actions
    .map((action, i) => ({ action, i, rank: matchRank(action, query) }))
    .filter(
      (entry): entry is { action: Action; i: number; rank: number } =>
        entry.rank !== undefined
    )
    .sort((a, b) => a.rank - b.rank || a.i - b.i)
    .map(({ action }) => action);
  if (matches.length === 0) return { groups: [], items };
  return {
    groups: [{ heading: { kind: 'results' }, entries: entriesOf(matches) }],
    items,
  };
}
