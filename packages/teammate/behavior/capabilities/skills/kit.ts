/**
 * The step kit: everything a skill does, it does through these. Each step is
 * high level (a browser subgoal, a vault paste, a code from the mailbox), so
 * a skill never holds a selector, a value from the vault, or a Playwright
 * page. The kit is a port: the agent's process builds the real one, a replay
 * test builds one from a recording, and the runner hands a skill only the
 * parts its `needs` name.
 */
import type { Stepped } from '../browser/browse.ts';
import type { Scope } from '../memory/config.ts';
import type { Entry } from '../memory/entry.ts';
import type { Line } from '../memory/index.ts';
import type { SecretItem } from '../secrets/index.ts';
import type { SecretField } from '../secrets/wire.ts';
import type { LayerChange } from '../self/gates.ts';
import type { Applied, History, Proposal, ScheduleView } from './self.ts';

/** How a change to the teammate's own layer went. */
export type Developed =
  | { readonly kind: 'landed'; readonly sha: string }
  | { readonly kind: 'refused'; readonly reason: string };

/** One memory area's policy, as a self skill reads it from `config/memory.json`. */
export type MemoryPolicy = {
  readonly compactAfterEntries?: number;
  readonly retentionDays?: number;
};

/**
 * One browser subgoal: an instruction plus where to stop. The same shape as
 * the browser's fast loop (`runSubgoal`), so either engine can run it.
 */
export type Subgoal = {
  /** "Open example.com and get to its sign-in form; stop at the form." */
  readonly goal: string;
  /** Browser actions at most. */
  readonly maxSteps?: number;
};

/**
 * Why a subgoal came back. The fast loop's reasons: `secret_field` wants a
 * paste, `captcha` a human check solved, `dialog` an answer, `no_text` a
 * value the goal didn't give, `no_code` a code that never reached the
 * agent's own mailbox (the fast loop reads and types emailed codes itself).
 */
export type SubgoalReason =
  | 'done'
  | 'blocked'
  | 'unsure'
  | 'no_progress'
  | 'captcha'
  | 'secret_field'
  | 'no_text'
  | 'step_limit'
  | 'unanswered'
  | 'dialog'
  | 'failing'
  /** A step was refused as dangerous: ask people (`confirmWithPeople`), then do it with the approval. */
  | 'dangerous'
  /** The engine waited for a code in the agent's own mailbox and none came: ask for a new one, or retry. */
  | 'no_code';

/** What a subgoal returns: the part of the fast loop's outcome a skill reads. */
export type SubgoalResult = {
  /** `done` means the engine thinks the subgoal is met: verify before relying on it. */
  readonly status: 'done' | 'handed_back';
  readonly reason: SubgoalReason;
  /** What it needs, in plain words. */
  readonly detail: string;
  /** The page as it is now. */
  readonly page: Stepped;
};

/** A vault field to paste, or the item's current one-time code. */
export type Secret =
  | { readonly item: SecretItem; readonly field: SecretField }
  | { readonly item: SecretItem; readonly code: true };

/** Which mail to look in: from whom (a part of the address or name), and since when (ISO instant). */
export type MailQuery = {
  readonly from?: string;
  readonly since: string;
};

/** Mail a skill is about to wait for: from this domain, until this ISO instant. */
export type MailExpected = {
  readonly fromDomain: string;
  readonly until: string;
};

/**
 * What must be true on the page for a claim to hold. Every part given must
 * hold. Model text is never proof: these are read from the page itself.
 */
export type Proof = {
  /** The page's address contains this (a host, a path). */
  readonly urlIncludes?: string;
  /** The page's address no longer contains this (the sign-in path). */
  readonly urlExcludes?: string;
  /** The page shows this text. */
  readonly shows?: string;
  /** The page doesn't show this text (an error, the sign-in button). */
  readonly hides?: string;
  /** The page has no text field whose name has any of these in it (the password or code field of a sign-in form). */
  readonly noFields?: readonly string[];
};

export type Kit = {
  /** Runs one browser subgoal on the current tab. */
  readonly subgoal: (request: Subgoal) => Promise<SubgoalResult>;
  /** Opens a page (http or https) in the current tab. */
  readonly open: (url: string) => Promise<Stepped>;
  /**
   * Has the human check on the current page solved (`solveCaptcha`), giving
   * the reason it is needed. True when the page is clear of it.
   */
  readonly captcha: (reason: string) => Promise<boolean>;
  /** The current tab as it is now. */
  readonly page: () => Promise<Stepped>;
  /**
   * Pastes a vault field or code into the field `where` describes ("the
   * password field"). The value never reaches the skill or a model.
   */
  readonly paste: (secret: Secret, where: string) => Promise<Stepped>;
  /** Types a value that isn't a secret (an emailed code) into the field `where` describes. */
  readonly enter: (value: string, where: string) => Promise<Stepped>;
  readonly vault: {
    /** Whether this exact item (by team and id) is in the vault and usable now. */
    readonly usable: (item: SecretItem) => Promise<boolean>;
    /**
     * Makes a new login in the vault with a strong password made here, for
     * an account it is about to create: paste the password where the site
     * asks. The value never reaches the skill or a model.
     */
    readonly newLogin: (login: {
      readonly name: string;
      readonly url: string;
      readonly username: string;
    }) => Promise<SecretItem>;
  };
  readonly mailbox: {
    /** The agent's own address. */
    readonly address: () => Promise<string>;
    /**
     * Says the agent expects mail from a site's domain until an ISO instant,
     * so its automated mail (a code from a no-reply sender) wakes the agent.
     * Call it before the site sends the mail.
     */
    readonly expect: (expected: MailExpected) => Promise<void>;
    /** The newest verification code in matching mail, waiting a while for it to arrive. */
    readonly code: (query: MailQuery) => Promise<string | undefined>;
    /** The newest confirmation or sign-in link in matching mail, waiting a while for it. */
    readonly link: (query: MailQuery) => Promise<string | undefined>;
  };
  readonly chat: {
    /** Asks the owner; the run ends as `needs_owner` and the job is picked up when they answer. */
    readonly ask: (question: string) => Promise<never>;
  };
  /**
   * Checks `proof` against the page and returns `output` when it holds; the
   * run fails with what the page showed when it doesn't.
   */
  readonly verify: <Output>(
    claim: string,
    proof: Proof,
    output: Output
  ) => Promise<Output>;
  /** The teammate itself: its record, its memory, and changes to how it works. */
  readonly self: {
    /** What it did since an instant (ISO): skill runs by outcome, and its changes to itself. */
    readonly history: (since: string) => Promise<History>;
    /** Writes a note to its memory (`reflections/<name>.md`), replacing one by that name. */
    readonly note: (name: string, markdown: string) => Promise<void>;
    /** A model's answer to `task` about `facts`: for reflection, never for page steps. */
    readonly think: (task: string, facts: unknown) => Promise<string>;
    /** Its schedules. */
    readonly schedules: () => Promise<readonly ScheduleView[]>;
    /**
     * Proposes a change to how it works. The agent's process checks it
     * against the base limits and the rate limits, and makes it or says why
     * not; either way it goes in the changes log.
     */
    readonly propose: (proposal: Proposal) => Promise<Applied>;
    /**
     * Changes its own layer (principles, persona, and what its owner said
     * in AGENT.md) through the self area's gates: a refusal names the gate.
     * A change that lands restarts the agent.
     */
    readonly develop: (change: LayerChange) => Promise<Developed>;
    /** Its memory, through the memory capability: what tidying reads and rewrites. */
    readonly memory: {
      readonly policy: () => Promise<Readonly<Record<Scope, MemoryPolicy>>>;
      readonly catalog: (scope: Scope) => Promise<readonly Line[]>;
      readonly recall: (scope: Scope, id: string) => Promise<Entry | undefined>;
      readonly remember: (
        scope: Scope,
        entry: {
          readonly title: string;
          readonly body: string;
          readonly tags?: readonly string[];
          readonly id?: string;
        }
      ) => Promise<string>;
      readonly forget: (scope: Scope, id: string) => Promise<boolean>;
      /** Removes what the retention policy says is due; returns what went. */
      readonly prune: () => Promise<
        readonly { readonly scope: Scope; readonly id: string }[]
      >;
    };
  };
  /** The teammate's own profile facts (name, and any Profile entries from identity.md). */
  readonly profile: () => Promise<Readonly<Record<string, string>>>;
  /** Now, as an ISO instant: for "mail since". */
  readonly now: () => string;
};
