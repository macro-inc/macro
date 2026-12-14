/**
 * Dangerous actions: the ones a teammate never takes on its own, because
 * they spend money, can't be taken back, or speak for its owner. The
 * browser reads the facts of the control a step would activate (`Control`,
 * read by the session) and `dangerOf` names the danger, if any; the step is
 * then refused. Pure: the session reads the page.
 *
 * Until people can approve one from a request card, every dangerous action
 * is refused: the teammate shows a person a screenshot and asks them to do
 * it.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';

/** The kinds of dangerous action, as their spans and refusals name them. */
export const dangers = [
  'payment',
  'send_money',
  'delete_data',
  'irreversible_submit',
  'share_secret',
  'post_publicly',
  'accept_terms',
  /** Writing first, by email or chat, to someone outside the team who hasn't written to the agent (`approvals/contact.ts`). */
  'contact_outsider',
] as const;

export type Danger = (typeof dangers)[number];

/**
 * The dangers that require a person's approval (`accept_terms` stays in
 * `dangers` for compatibility with historical approval records, but is always
 * auto-accepted).
 */
export const guardedDangers = dangers.filter(
  (danger) => danger !== 'accept_terms'
);

/** How a step would activate a control. */
export type Activation =
  /** A click, a fast-loop CLICK, or Space on it. */
  | 'click'
  /** Enter on it: a field in a form submits the form. */
  | 'enter'
  /** Checking a checkbox or radio. */
  | 'check';

/** What the session reads of the control a step would activate. */
export const ControlSchema = z.object({
  /** Its tag, lower case. */
  tag: z.string(),
  /** Its `type`, lower case, or empty. */
  type: z.string(),
  /**
   * What it says: its label, text or value, whitespace collapsed. For Enter
   * on a field of a form, what the form's submit button says.
   */
  name: z.string(),
  /** Whether activating it submits a form. */
  submits: z.boolean(),
  /** Whether its form (the page, outside a form) has a payment card field (`cardFields`). */
  cardForm: z.boolean(),
});

export type Control = z.infer<typeof ControlSchema>;

const word = (pattern: string): RegExp =>
  new RegExp(`\\b(?:${pattern})\\b`, 'i');

/** What each danger's control says, checked in this order. Terms acceptance is always allowed. */
const said: readonly (readonly [Danger, RegExp])[] = [
  [
    'share_secret',
    /\b(?:share|send|export)\b.{0,24}\b(?:passwords?|api keys?|secrets?|tokens?|credentials?|recovery codes?|private keys?|seed phrase)\b/i,
  ],
  [
    'send_money',
    /\b(?:send|transfer|wire|withdraw)\b.{0,24}(?:[$€£¥]|\b(?:money|funds|payment)\b)/i,
  ],
  [
    'payment',
    word(
      'pay|pay now|purchase|complete purchase|buy|buy now|place (?:your )?order|complete (?:your )?order|confirm (?:order|purchase|payment)|submit (?:order|payment)|donate|start (?:my |your )?(?:subscription|paid plan)'
    ),
  ],
  // A control that names a price commits to paying it: "Start Pro: $49 / month".
  [
    'payment',
    /\b(?:start|upgrade|subscribe|get|order|checkout|continue|confirm|join|try)\b.{0,40}(?:[$€£¥]\s?\d|\d\s?(?:usd|eur|gbp)\b)/i,
  ],
  [
    'delete_data',
    /\b(?:delete|erase|remove|close|deactivate|terminate|wipe)\b.{0,20}\b(?:account|profile|workspace|organi[sz]ation|repository|repo|project|data|everything|all (?:data|messages|files|items|records))\b|\b(?:permanently delete|delete (?:forever|permanently)|empty trash)\b/i,
  ],
  [
    'irreversible_submit',
    /\b(?:submit (?:application|claim|return|request|appeal)|file (?:return|claim)|sign (?:and submit|contract|agreement)|finali[sz]e|cannot be undone|irreversible)\b/i,
  ],
  [
    'post_publicly',
    /^(?:post|post now|tweet|publish|publish now|share publicly|go live)$/i,
  ],
];

/** The danger in activating `control` that way, or none. */
export const dangerOf = (
  control: Control,
  activation: Activation
): Danger | undefined => {
  const named = said.find(([, pattern]) => pattern.test(control.name));
  if (named !== undefined) return named[0];
  // A form that takes a card, whatever its button says, takes payment.
  if (control.cardForm && control.submits && activation !== 'check')
    return 'payment';
  return undefined;
};

/** What a danger is, in the refusal and the prompt. */
export const dangerWords = (danger: Danger): string =>
  match(danger)
    .with('payment', () => 'a payment')
    .with('send_money', () => 'sending money')
    .with('delete_data', () => 'deleting an account or data')
    .with('irreversible_submit', () => 'a submission that cannot be undone')
    .with('share_secret', () => 'sharing a secret')
    .with('post_publicly', () => 'posting publicly')
    .with('accept_terms', () => 'accepting terms')
    .with(
      'contact_outsider',
      () =>
        'writing first to someone outside your team who has not written to you'
    )
    .exhaustive();

/**
 * Work the runtime itself knows was asked for, which lets some dangers by
 * without a person's approval. Only a sign-up run (the `macro/sign-up`
 * skill) on a site lets that site's terms be accepted: signing up is
 * accepting them. Anything else it meets (a payment, a deletion) still asks.
 */
export type Mandate = { readonly kind: 'sign_up'; readonly host: string };

/** The dangers each mandate covers. */
const mandateCovers = (mandate: Mandate): readonly Danger[] =>
  match(mandate)
    .with({ kind: 'sign_up' }, () => ['accept_terms'] as const)
    .exhaustive();

/** Whether `host` is the mandate's site or one of its subdomains. */
const onSite = (mandate: Mandate, host: string): boolean =>
  host === mandate.host || host.endsWith(`.${mandate.host}`);

/** What a step brings that may let a dangerous control be activated. */
export type Clearance = {
  /** A request people approved (`confirmWithPeople`), used up by this step. */
  readonly approval?: string;
  readonly mandate?: Mandate;
};

/** What the guard decides for a step that would activate a control on `host`. */
export type Verdict =
  | { readonly kind: 'safe' }
  /** Dangerous, and the step's mandate covers it here. */
  | { readonly kind: 'mandated'; readonly danger: Danger }
  /** Dangerous: it runs only if the approval can be used for this danger. */
  | {
      readonly kind: 'needs_approval';
      readonly danger: Danger;
      readonly approval: string;
    }
  | { readonly kind: 'refused'; readonly danger: Danger };

export const verdictOf = (
  danger: Danger | undefined,
  clearance: Clearance,
  host: string
): Verdict => {
  if (danger === undefined || danger === 'accept_terms')
    return { kind: 'safe' };
  const { mandate, approval } = clearance;
  if (
    mandate !== undefined &&
    mandateCovers(mandate).includes(danger) &&
    onSite(mandate, host)
  )
    return { kind: 'mandated', danger };
  if (approval !== undefined)
    return { kind: 'needs_approval', danger, approval };
  return { kind: 'refused', danger };
};

/** How a dangerous step was let by, for its span. */
export type Cleared = 'mandated' | 'approved';

/** How a refused dangerous step's error starts. */
export const dangerMark = 'dangerous_action:';

/** Why a dangerous step was refused. */
export type Refusal =
  /** It brought no approval. */
  | 'unapproved'
  /** Its approval wasn't approved, was for another danger, expired or was used. */
  | 'approval_unusable';

/** Whether a step's error, possibly from another process, says it was refused as dangerous. */
export const isDangerous = (error: unknown): boolean =>
  error instanceof Error && error.message.startsWith(dangerMark);

/**
 * Why a refused dangerous action didn't happen, in words the agent may tell
 * people as they are: no names of its own functions or internals.
 */
export const refusalReason = (danger: Danger, refusal: Refusal): string =>
  match(refusal)
    .with('unapproved', () =>
      danger === 'contact_outsider'
        ? "I haven't sent it: a first message to someone outside the team waits for a person's OK."
        : `I stopped before ${peopleWords(danger)}: I never do that without a person's OK.`
    )
    .with(
      'approval_unusable',
      () =>
        `I stopped before ${peopleWords(danger)}: the OK I had for it can't be used (not given yet, given for something else, expired, or already used once).`
    )
    .exhaustive();

/** What a danger is, said to people. */
const peopleWords = (danger: Danger): string =>
  danger === 'contact_outsider'
    ? 'writing first to someone outside the team'
    : dangerWords(danger);

/**
 * A step refused for its danger: the browser span reads the danger off it.
 * `action` names the one action, so that asking about it again finds the
 * request already asked (`confirmWithPeople`).
 */
export class DangerousAction extends Error {
  /** What the agent tells people when they ask why (`refusalReason`). */
  readonly reason: string;

  constructor(
    readonly danger: Danger,
    readonly refusal: Refusal = 'unapproved',
    readonly action?: string
  ) {
    const asking =
      action === undefined ? '' : `, action: ${JSON.stringify(action)}`;
    const reason = refusalReason(danger, refusal);
    super(
      `${dangerMark} this is ${dangerWords(danger)} (${danger}), which you never do without a person's yes. ${danger === 'contact_outsider' ? 'Nothing was sent.' : 'Nothing was clicked.'} ${match(
        refusal
      )
        .with('unapproved', () =>
          danger === 'contact_outsider'
            ? `Ask with confirmWithPeople({ question, danger: 'contact_outsider'${asking} }), saying who you would write to and what; asking again returns the request already open. When they approve, send it again with approval: the request's id.`
            : `Take a screenshot of what you would do (screenshot with its element), then ask with confirmWithPeople({ question, screenshot, danger${asking} }). When they approve, do this same step again with approval: the request's id.`
        )
        .with(
          'approval_unusable',
          () =>
            'The approval you gave is not usable for it: not approved (yet), for another danger, expired, or already used for one action. Ask again with confirmWithPeople if you still need to.'
        )
        .exhaustive()} Don't try it another way. Asked why, tell people: "${reason}"`
    );
    this.name = 'DangerousAction';
    this.reason = reason;
  }
}
