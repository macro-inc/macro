/**
 * How a job reads as a Macro task: people as mentions or first names, never
 * their raw Macro ids, which a task's title and body would otherwise show to
 * everyone who can see it.
 */

import { emailOf } from '../../context/user-id.ts';

/** A Macro user mention: shows their name, keeps their id out of the text. */
export const mention = (id: string): string =>
  `<m-user-mention>${JSON.stringify({ userId: id, email: emailOf(id) })}</m-user-mention>`;

/** A raw Macro id (`macro|<email>`), which tasks never show; not one inside a mention. */
const rawId = /(?<!")macro\|[^\s,;:)\]"<]+/gu;

/** A raw id in parentheses or brackets after a name: "Ann Lee (macro|…)". */
const idAfterName = /\s*[([](macro\|[^\s)\]"<]+)[)\]]/gu;

/**
 * A job's task as the task's body: a raw id after a name is dropped, with the
 * person named once more as a mention at the end (so the run still has their
 * id), and an id alone becomes a mention, which shows their name.
 */
export const taskBody = (task: string): string => {
  const named = new Set<string>();
  const text = task
    .trim()
    .replace(idAfterName, (_whole, id: string) => {
      named.add(id);
      return '';
    })
    .replace(rawId, (id) => mention(id));
  const people = [...named].filter((id) => !text.includes(mention(id)));
  return people.length === 0
    ? text
    : `${text}\n\nPeople: ${people.map(mention).join(', ')}`;
};

/**
 * A job's label as the task's title: the short imperative the brain wrote,
 * with names only (a raw id after a name is dropped, one alone removed).
 */
export const taskTitle = (title: string): string =>
  title.replace(idAfterName, '').replace(rawId, '').replace(/\s+/g, ' ').trim();
