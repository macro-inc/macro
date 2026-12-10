import { emailToMacroId } from '@core/user/macroId';
import { useTagOptionSummaries } from '@property/tags/tag-sets-context';
import { useEmailRecipientSource } from '@queries/contacts/recipient-source';
import { useEmailSearchCorrespondents } from '@queries/email/correspondents';
import { useEmailUserLabelsQuery } from '@queries/email/labels';
import { queryReadyGate } from '@queries/gate';
import { ApiLabelType } from '@service-email/generated/schemas/apiLabelType';
import type { EmailCorrespondentOperator } from '@service-search/client';
import { type Accessor, createMemo } from 'solid-js';
import {
  emailSearchNameBeingTyped,
  emailSearchValueBeingTyped,
} from '../search/create-email-search-suggestions';
import {
  canMailAddress,
  type EmailSearchLabel,
  type EmailSearchPerson,
} from '../search/email-search-operators';

type RecipientUser = {
  id: string;
  data: { email: string; name?: string | null };
};

/**
 * The people to list, in the order given: each address once, only those mail
 * can reach, and a name only when it says more than the address.
 */
export function toEmailSearchPeople(
  users: readonly RecipientUser[]
): EmailSearchPerson[] {
  const seen = new Set<string>();
  return users.flatMap((user) => {
    const email = user.data.email.trim().toLowerCase();
    if (seen.has(email) || !canMailAddress(email)) return [];
    seen.add(email);
    const name = user.data.name?.trim();
    return [
      { id: user.id, email, name: name && name !== email ? name : undefined },
    ];
  });
}

/**
 * The person's tags, then their inboxes' own labels. A provider's system
 * labels (Gmail's Inbox, Sent, Unread, Important and categories) are left
 * out: Mail names those as views, states and its own sorting.
 */
export function toEmailSearchLabels(
  tags: readonly { label: string }[],
  labels: readonly { name: string; type: string }[]
): EmailSearchLabel[] {
  return [
    ...tags.map((tag): EmailSearchLabel => ({ name: tag.label, kind: 'tag' })),
    ...labels
      .filter((label) => label.type === ApiLabelType.User)
      .map((label): EmailSearchLabel => ({ name: label.name, kind: 'label' })),
  ];
}

function correspondentOperator(
  key: string | undefined
): EmailCorrespondentOperator | undefined {
  return key === 'from' || key === 'to' ? key : undefined;
}

export function createEmailSearchPeople(
  search: Accessor<string>,
  active: Accessor<boolean>,
  createSource: typeof useEmailRecipientSource = useEmailRecipientSource,
  createCorrespondents: typeof useEmailSearchCorrespondents = useEmailSearchCorrespondents
): Accessor<EmailSearchPerson[]> {
  const typing = createMemo(() =>
    active() ? emailSearchValueBeingTyped(search()) : undefined
  );
  const name = createMemo(() =>
    active() ? emailSearchNameBeingTyped(search()) : undefined
  );
  const namesPerson = () => typing()?.kind === 'person';
  const findsPeople = () => namesPerson() || name() !== undefined;
  const operator = createMemo(() => {
    const current = typing();
    return current?.kind === 'person'
      ? correspondentOperator(current.key)
      : undefined;
  });

  const recipients = createSource(
    {
      search: () => (namesPerson() ? (typing()?.value ?? '') : (name() ?? '')),
      enabled: findsPeople,
      selfId: () => undefined,
      includeSelf: () => true,
    },
    { excludeAutomated: false }
  );

  const correspondents = createCorrespondents({
    operator,
    query: () => (operator() ? (typing()?.value ?? '') : ''),
    enabled: () => active() && operator() !== undefined,
  });

  return createMemo((): EmailSearchPerson[] => {
    if (!findsPeople()) return [];
    const localItems = recipients.items();
    const serverRows = operator() ? correspondents() : [];
    if (serverRows.length === 0) return toEmailSearchPeople(localItems);

    const localByEmail = new Map<string, RecipientUser>();
    for (const item of localItems) {
      const lower = item.data.email.trim().toLowerCase();
      if (lower && !localByEmail.has(lower)) localByEmail.set(lower, item);
    }

    const serverItems: RecipientUser[] = serverRows.map((row) => {
      const lower = row.email.trim().toLowerCase();
      const local = localByEmail.get(lower);
      return {
        id: local?.id ?? emailToMacroId(lower) ?? lower,
        data: {
          email: lower,
          name: row.name ?? local?.data.name,
        },
      };
    });

    return toEmailSearchPeople([...serverItems, ...localItems]);
  });
}

/**
 * The people and labels Mail's search field offers after an operator that
 * names them (`from:an`, `label:trav`), and the people a plain word may name
 * (`ana`). Each is read only while the field is `active` (open and focused)
 * and such an operator or word is being typed: `from:` and `to:` combine
 * correspondents from the person's mail (including automated senders) with
 * local people ranked by the email affinity profile, while plain words keep
 * local people alone and labels list tags plus the inboxes' own labels.
 */
export function useEmailSearchValues(
  search: Accessor<string>,
  active: Accessor<boolean>
): {
  people: Accessor<EmailSearchPerson[]>;
  labels: Accessor<EmailSearchLabel[]>;
} {
  const typing = createMemo(() =>
    active() ? emailSearchValueBeingTyped(search()) : undefined
  );
  const namesLabel = () => typing()?.kind === 'label';
  const people = createEmailSearchPeople(search, active);

  const mailboxLabels = useEmailUserLabelsQuery(namesLabel);
  const tags = useTagOptionSummaries();
  const labels = createMemo((): EmailSearchLabel[] => {
    if (!namesLabel()) return [];
    const own = queryReadyGate(mailboxLabels) ? mailboxLabels.data.labels : [];
    return toEmailSearchLabels(tags(), own);
  });

  return { people, labels };
}
