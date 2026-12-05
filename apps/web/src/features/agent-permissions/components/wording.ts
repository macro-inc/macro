/**
 * Plain words for what an agent asks to do, built from SDK methods' kinds and
 * entities: "read your CRM and contacts, and send with your email". Each
 * sentence is a list of segments so a card can highlight the verbs and the
 * things they touch, as the designs do.
 */

import { formatLocale, t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import {
  type DeclineReason,
  type MethodInfo,
  PERMISSION_KINDS,
  type PermissionKind,
  type PermissionState,
  type PermissionTarget,
  type ProposedChange,
  type ResolvedLevel,
} from '../core/model';
import {
  type EntityName,
  groupByKind,
  humanizeEntity,
  labelInSentence,
  summaryTitle,
} from '../core/permissions';

export type Segment = { text: string; highlight?: boolean };

/** Stands in for a list of segments inside a translated template. */
const SLOT = '\u0001';
/** A second list in the same template. */
const SECOND_SLOT = '\u0002';

/** `send <h>email</h>` → plain and highlighted segments. */
export function markedSegments(text: string): Segment[] {
  const segments: Segment[] = [];
  const pattern = /<h>(.*?)<\/h>/g;
  let last = 0;
  for (const found of text.matchAll(pattern)) {
    const index = found.index ?? 0;
    if (index > last) segments.push({ text: text.slice(last, index) });
    segments.push({ text: found[1] ?? '', highlight: true });
    last = index + found[0].length;
  }
  if (last < text.length) segments.push({ text: text.slice(last) });
  return segments;
}

/** A translated template with one `SLOT` filled by `slot`. */
function fill(template: string, slot: Segment[]): Segment[] {
  const [before = '', ...rest] = template.split(SLOT);
  return [
    ...markedSegments(before),
    ...(rest.length > 0 ? slot : []),
    ...markedSegments(rest.join('')),
  ];
}

/** Items joined the locale's way: "a, b, and c". */
export function joinSegments(items: readonly Segment[][]): Segment[] {
  if (items.length <= 1) return items[0] ?? [];
  const parts = new Intl.ListFormat(formatLocale(), {
    type: 'conjunction',
  }).formatToParts(items.map((_, index) => String(index)));
  return parts.flatMap((part) =>
    part.type === 'element'
      ? (items[Number(part.value)] ?? [])
      : [{ text: part.value }]
  );
}

export function segmentsText(segments: readonly Segment[]): string {
  return segments.map((segment) => segment.text).join('');
}

function highlightedList(labels: readonly string[]): Segment[] {
  return joinSegments(
    labels.map((label) => [{ text: label, highlight: true }])
  );
}

function entityLabels(entities: readonly EntityName[]): string[] {
  return entities.map((entity) => labelInSentence(entity.label));
}

function kindPhrase(
  kind: PermissionKind,
  whose: string,
  labels: readonly string[]
): Segment[] {
  const template = match(kind)
    .with('read', () =>
      t('agentPermissionsChat.phraseRead', { whose, entities: SLOT })
    )
    .with('write', () =>
      t('agentPermissionsChat.phraseWrite', { whose, entities: SLOT })
    )
    .with('send', () =>
      t('agentPermissionsChat.phraseSend', { whose, entities: SLOT })
    )
    .with('delete', () =>
      t('agentPermissionsChat.phraseDelete', { whose, entities: SLOT })
    )
    .exhaustive();
  return fill(template, highlightedList(labels));
}

/**
 * What the methods do, as one phrase per kind: "read your CRM and contacts,
 * and send with your email". `whose` is "your" or "Eric’s".
 */
export function actionSegments(
  methods: readonly MethodInfo[],
  whose: string
): Segment[] {
  return joinSegments(
    groupByKind(methods).map((group) =>
      kindPhrase(group.kind, whose, entityLabels(group.entities))
    )
  );
}

/** "Allow Macro to read your CRM?", for the approver. */
export function allowQuestion(
  agent: string,
  methods: readonly MethodInfo[]
): Segment[] {
  return fill(
    t('agentPermissionsChat.allowQuestion', { agent, action: SLOT }),
    actionSegments(methods, t('agentPermissionsChat.your'))
  );
}

/** "Macro wants to read Eric’s CRM.", for everyone waiting on the approver. */
export function wantsTo(
  agent: string,
  owner: string,
  methods: readonly MethodInfo[]
): string {
  return segmentsText(
    fill(
      t('agentPermissionsChat.wantsTo', { agent, action: SLOT }),
      actionSegments(methods, t('agentPermissionsChat.theirs', { name: owner }))
    )
  );
}

/** "Blocked: Macro’s permissions don’t allow it to delete your tasks." */
export function blockedBody(
  agent: string,
  methods: readonly MethodInfo[]
): Segment[] {
  return fill(
    t('agentPermissionsChat.blockedBody', { agent, action: SLOT }),
    actionSegments(methods, t('agentPermissionsChat.your'))
  );
}

function plainList(labels: readonly string[]): string {
  if (labels.length <= 1) return labels[0] ?? '';
  return new Intl.ListFormat(formatLocale(), { type: 'conjunction' }).format(
    labels
  );
}

function kindTitle(kind: PermissionKind, entities: string): string {
  return match(kind)
    .with('read', () => t('agentPermissionsChat.titleRead', { entities }))
    .with('write', () => t('agentPermissionsChat.titleWrite', { entities }))
    .with('send', () => t('agentPermissionsChat.titleSend', { entities }))
    .with('delete', () => t('agentPermissionsChat.titleDelete', { entities }))
    .exhaustive();
}

/**
 * A short title for a run's methods, for its row in the transcript: one
 * method's own summary, else "Read CRM and contacts, send with email".
 */
export function methodsTitle(methods: readonly MethodInfo[]): string {
  const [only] = methods;
  if (methods.length === 1 && only) return summaryTitle(only.summary);
  const titles = groupByKind(methods).map((group, index) => {
    const title = kindTitle(
      group.kind,
      plainList(entityLabels(group.entities))
    );
    return index === 0 ? title : title.charAt(0).toLowerCase() + title.slice(1);
  });
  return plainList(titles);
}

export function kindName(kind: PermissionKind): string {
  return match(kind)
    .with('read', () => t('agentPermissionsChat.kindRead'))
    .with('write', () => t('agentPermissionsChat.kindWrite'))
    .with('send', () => t('agentPermissionsChat.kindSend'))
    .with('delete', () => t('agentPermissionsChat.kindDelete'))
    .exhaustive();
}

export function stateName(state: PermissionState): string {
  return match(state)
    .with('allow', () => t('agentPermissionsChat.stateAllow'))
    .with('ask', () => t('agentPermissionsChat.stateAsk'))
    .with('deny', () => t('agentPermissionsChat.stateDeny'))
    .exhaustive();
}

/** Which setting decided a row, in words. */
export function levelName(
  level: ResolvedLevel,
  target: PermissionTarget
): string {
  return match(level)
    .with('session', () => t('agentPermissionsChat.levelSession'))
    .with('method', () => t('agentPermissionsChat.levelMethod'))
    .with('entity_kind', () =>
      t('agentPermissionsChat.levelEntityKind', {
        entity: 'entity' in target ? humanizeEntity(target.entity) : '',
      })
    )
    .with('kind', () =>
      t('agentPermissionsChat.levelKind', {
        kind: 'kind' in target ? kindName(target.kind).toLowerCase() : '',
      })
    )
    .with('default', () => t('agentPermissionsChat.levelDefault'))
    .with('unknown', () => t('agentPermissionsChat.levelUnknown'))
    .exhaustive();
}

/** A target's entity column: its label, "All" for a kind, else the method. */
/** What the catalog says of a single method, for its table row. */
export type MethodLabel = { entityLabel: string; kind: PermissionKind };

/**
 * A target's entity column: the entity's label, "All entities" for a kind,
 * and for a single method its entity's label when known (the key goes
 * beside it, `targetMethod`), else the key.
 */
export function targetEntity(
  target: PermissionTarget,
  label?: string,
  method?: MethodLabel
): string {
  if ('method' in target) return method?.entityLabel ?? target.method;
  if ('entity' in target) return label ?? humanizeEntity(target.entity);
  return t('agentPermissionsChat.allEntities');
}

/** A target's action column: its kind, or a single method's when known. */
export function targetAction(
  target: PermissionTarget,
  method?: MethodLabel
): string {
  if ('kind' in target) return kindName(target.kind);
  return method ? kindName(method.kind) : '';
}

/** A single method's key, shown under its entity once that is named. */
export function targetMethod(
  target: PermissionTarget,
  method?: MethodLabel
): string | undefined {
  return 'method' in target && method ? target.method : undefined;
}

/** "Tasks · Write", "Send", or the method key, for a one-line mention. */
export function targetLabel(target: PermissionTarget): string {
  if ('method' in target) return target.method;
  if ('entity' in target) {
    return `${humanizeEntity(target.entity)} · ${kindName(target.kind)}`;
  }
  return kindName(target.kind);
}

/** A kind's verb alone, marked for highlight: `<h>change</h>`. */
function kindVerb(kind: PermissionKind): string {
  return match(kind)
    .with('read', () => t('agentPermissionsChat.verbRead'))
    .with('write', () => t('agentPermissionsChat.verbWrite'))
    .with('send', () => t('agentPermissionsChat.verbSend'))
    .with('delete', () => t('agentPermissionsChat.verbDelete'))
    .exhaustive();
}

function proposalPhrase(kind: PermissionKind, labels: Segment[]): Segment[] {
  const template = match(kind)
    .with('read', () =>
      t('agentPermissionsChat.proposalRead', { entities: SLOT })
    )
    .with('write', () =>
      t('agentPermissionsChat.proposalWrite', { entities: SLOT })
    )
    .with('send', () =>
      t('agentPermissionsChat.proposalSend', { entities: SLOT })
    )
    .with('delete', () =>
      t('agentPermissionsChat.proposalDelete', { entities: SLOT })
    )
    .exhaustive();
  return fill(template, labels);
}

/**
 * The question over a ChangePermissions proposal: "Always allow Macro to send
 * with channels?" for one change, "Allow Macro to change and delete tasks in
 * every conversation?" for several, and a plain question when a change only
 * moves something from deny to ask.
 */
export function proposalQuestion(
  agent: string,
  proposed: readonly Pick<ProposedChange, 'target' | 'proposed'>[]
): Segment[] {
  if (proposed.some((change) => change.proposed !== 'allow')) {
    return [{ text: t('agentPermissionsChat.changeQuestion', { agent }) }];
  }
  const byKind = PERMISSION_KINDS.map((kind) => {
    const labels: string[] = [];
    for (const { target } of proposed) {
      if ('method' in target || target.kind !== kind) continue;
      const label =
        'entity' in target
          ? labelInSentence(humanizeEntity(target.entity))
          : t('agentPermissionsChat.everything');
      if (!labels.includes(label)) labels.push(label);
    }
    return { kind, labels };
  }).filter((group) => group.labels.length > 0);
  const methods = proposed.flatMap(({ target }) =>
    'method' in target ? [target.method] : []
  );
  const phrases: Segment[][] = [];
  const [first] = byKind;
  const shared =
    first !== undefined &&
    byKind.length > 1 &&
    byKind.every(
      (group) => group.labels.join('\u0000') === first.labels.join('\u0000')
    );
  if (shared) {
    // Every kind touches the same things: "change and delete tasks".
    const template = t('agentPermissionsChat.proposalShared', {
      verbs: SLOT,
      entities: SECOND_SLOT,
    });
    const [beforeEntities = '', ...afterEntities] = template.split(SECOND_SLOT);
    phrases.push([
      ...fill(
        beforeEntities,
        joinSegments(
          byKind.map((group) => markedSegments(kindVerb(group.kind)))
        )
      ),
      ...highlightedList(first.labels),
      ...markedSegments(afterEntities.join('')),
    ]);
  } else {
    for (const group of byKind) {
      phrases.push(proposalPhrase(group.kind, highlightedList(group.labels)));
    }
  }
  if (methods.length > 0) {
    phrases.push(
      fill(
        t('agentPermissionsChat.proposalMethod', { entities: SLOT }),
        highlightedList(methods)
      )
    );
  }
  const template =
    proposed.length === 1
      ? t('agentPermissionsChat.alwaysAllow', { agent, action: SLOT })
      : t('agentPermissionsChat.everyConversation', { agent, action: SLOT });
  return fill(template, joinSegments(phrases));
}

/** "Read and Send" for a note on kinds. */
export function kindList(kinds: readonly PermissionKind[]): string {
  return plainList(kinds.map(kindName));
}

/** How a held program ended, for its row. */
export function declineReasonName(reason: DeclineReason): string {
  return match(reason)
    .with('denied', () => t('agentPermissionsChat.denied'))
    .with('cancelled', () => t('agentPermissionsChat.cancelled'))
    .with('expired', () => t('agentPermissionsChat.notApprovedInTime'))
    .exhaustive();
}
