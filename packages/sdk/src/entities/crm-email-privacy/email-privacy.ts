import type {
  EmailCorrespondentGroup,
  EmailPolicyAudit,
  EmailPolicyChange,
  EmailPolicyCommand,
  EmailPolicyOutcome,
  EmailPolicyToken,
  EmailPolicyView,
  EmailPrivacyChange,
  EmailPrivacyMailbox,
  EmailPrivacySettings,
  EmailRuleValidation,
  SharedInboxPrivacy,
} from '../../../generated/storage/types.gen';
import { MacroError, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import { type IterationOptions, iterate } from '../../utils/pagination';
import { AgentSession } from '../agent-sessions/agent-session';
import { Agent } from '../agents/agent';
import { Link } from '../email/link';
import { EmailThread } from '../email/thread';
import { User } from '../users/user';
import { CrmEmailRulePreview } from './email-rule-preview';
import { CrmEmailRuleRevision } from './email-rule-revision';
import {
  type CrmEmailRuleSet,
  emailRules,
  emailRulesBody,
} from './email-rules';

/** The server's opaque observation; pass it unchanged, never refresh on conflict. */
export type CrmEmailPolicyToken = EmailPolicyToken;

/** A retry repeats this exact observation, key and command. */
export type CrmEmailPolicyWriteOptions = {
  /** The token returned by the inspection on which this decision was based. */
  ifPolicy: CrmEmailPolicyToken;
  /** One UUID per intended operation, reused only for its exact retries. */
  idempotencyKey: EmailPolicyCommand['request_id'];
  /** Target mailbox (primary, secondary or promoted shared inbox); omit for primary. */
  inbox?: Link;
};

/** Inspection is read-only, including before a member ever contributes. */
export type CrmEmailPolicy = {
  /** False means rule authoring is unavailable; do not attempt to bypass the gate. */
  authoringAvailable: boolean;
  /** Server explanation of whole-thread sharing, live targets and exclusions. */
  effect: string;
  /** Whether this mailbox currently contributes. */
  enabled: boolean;
  /** Exact current or prospective mailbox. */
  inbox?: Link;
  /** Address displayed for that mailbox. */
  mailboxEmail?: string;
  /** All eligible mail or selected whole threads. */
  mode: EmailPolicyView['mode'];
  /** Whether this policy belongs to a member mailbox or a promoted shared inbox. */
  ownerKind: EmailPolicyView['owner_kind'];
  /** Active saved definition, when selected. */
  revision?: CrmEmailRuleRevision;
  /** Saved selectors; handles do not fetch live target details. */
  rules?: CrmEmailRuleSet;
  /** Absent for legacy state while authoring is off. */
  token?: CrmEmailPolicyToken;
};

/** A committed result; replayed describes the old commit, not current sharing. */
export type CrmEmailPolicyResult = {
  /** Correlation with the owner's audit history, not an authorization token. */
  auditEventId: EmailPolicyOutcome['audit_event_id'];
  effect: string;
  enabled: boolean;
  mode: EmailPolicyOutcome['mode'];
  replayed: boolean;
  revision?: CrmEmailRuleRevision;
  token: CrmEmailPolicyToken;
};

/** Canonical selectors and bounded warnings; no contribution is granted. */
export type CrmEmailRuleValidation = {
  rules: CrmEmailRuleSet;
  effect: string;
  /** Indices in the canonical rules that may match most of this mailbox. */
  broadRuleIndices: EmailRuleValidation['broad_rule_indices'];
  /** Canonical rules whose live targets currently match nothing. */
  inactiveRuleIndices: EmailRuleValidation['inactive_rule_indices'];
};

/** How you correspond with a domain, in display order. */
export type CrmEmailCorrespondentGroup = EmailCorrespondentGroup;

/** One address at a correspondent domain. */
export type CrmEmailCorrespondent = {
  /** Lowercased address. */
  email: string;
  /** Display name from the latest message that carried one. */
  name?: string;
  lastInteraction: string;
};

/** One domain you correspond with, and its people. */
export type CrmEmailCorrespondentDomain = {
  /** Lowercased domain, as CRM keys a company by it. */
  domain: string;
  group: CrmEmailCorrespondentGroup;
  lastInteraction: string;
  /** People first, automated addresses last, newest first; capped. */
  people: CrmEmailCorrespondent[];
  /** Addresses found at the domain before the cap. */
  totalPeople: number;
};

/** A mailbox's recent correspondents, ranked by domain. */
export type CrmEmailCorrespondents = {
  inbox: Link;
  /** Start of the window read. */
  since: string;
  /** Ranked by group, then latest interaction; capped. */
  domains: CrmEmailCorrespondentDomain[];
  /** Domains found before the cap. */
  totalDomains: number;
};

/** Actor provenance comes from authenticated credentials, never the SDK request. */
export type CrmEmailPolicyHistoryEvent = {
  /** Stable event correlation identity. */
  id: string;
  action: EmailPolicyAudit['entry']['action'];
  actorKind: EmailPolicyAudit['entry']['actor_kind'];
  /** Authenticated team member who performed the action, when tracked. */
  actor?: User;
  agent?: Agent;
  agentSession?: AgentSession;
  createdAt: string;
  inbox: Link;
  /** Historical lifetime/version; neither grants permission to write. */
  consentIncarnation?: string;
  policyVersion: number;
  previousRevision?: CrmEmailRuleRevision;
  nextRevision?: CrmEmailRuleRevision;
  /** Bounded server metadata without mail content or expanded targets. */
  details: unknown;
};

/** One connected mailbox owned by the caller, with its CRM sharing state. */
export type CrmEmailPrivacyMailbox = {
  inbox: Link;
  email: string;
  isPrimary: boolean;
  enabled: boolean;
  mode: EmailPrivacyMailbox['mode'];
  canEnable: boolean;
};

/** One promoted shared inbox visible in the team's CRM settings. */
export type CrmSharedInboxPrivacy = {
  inbox: Link;
  email: string;
  enabled: boolean;
  mode: SharedInboxPrivacy['mode'];
  isConnected: boolean;
  canManage: boolean;
  canStop: boolean;
};

/** Existing consent and exclusions; CRM viewing permission is not required. */
export type CrmEmailPrivacySettings = {
  enabled: boolean;
  inbox?: Link;
  mailboxEmail?: string;
  mailboxes: CrmEmailPrivacyMailbox[];
  sharedInboxes: CrmSharedInboxPrivacy[];
  multiInboxAvailable: boolean;
  personalDomains: string[];
  teamDomains: string[];
  personalDomainWarnings: EmailPrivacySettings['personal_domain_warnings'];
  teamDomainWarnings: EmailPrivacySettings['team_domain_warnings'];
  canRemoveTeamDomains: boolean;
};

/** One private mailbox copy; another member's eligible copy remains visible. */
export type CrmExcludedEmailThread = {
  thread: EmailThread;
  inbox: Link;
  subject?: string;
};

/**
 * Own-member and connected shared-inbox contribution rules and exclusions, independent of CRM viewing access.
 *
 * @routing Use when reading or changing which emails from your mailboxes or a team shared inbox contribute to CRM; not inbox filters or another member's contribution.
 *
 * @agent
 * ## Email contribution
 *
 * `crm.emailPrivacy` manages the authenticated member's own mailboxes (primary and opted-in secondary) and, for team admins or owners connected to a promoted shared inbox, that shared inbox's contribution, even when CRM viewing is disabled. Pass an optional `inbox` handle to target a secondary or promoted shared inbox; omit it to target the member's primary mailbox. Read `get(inbox?)` before deciding, and use its exact token plus one UUID idempotency key per intended write. A member-authorized agent activates rules directly; no separate member confirmation is required. A 409 requires inspection and a new decision, never an automatic token refresh and retry. Restricted credentials and server rollout gates still apply.
 *
 * Explain that a matching participant shares the whole past/future thread, contact/company targets resolve live, and all exclusions override inclusions. Narrowing or withdrawal hides ineligible copies from that mailbox while CRM records remain; another member's independently eligible copy stays visible. `settings()` lists all connected mailboxes, enrolled or enrollable `sharedInboxes`, and domain exclusions; `excludedThreads()` reads private exceptions separately. Preview counts are optional, mailbox-local and bounded: only complete is exact; partial is a lower bound and stale/cancelled is not a current estimate. Replayed mutations describe the original commit, so inspect again to report current sharing.
 */
export class CrmEmailPrivacyNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Inspect sharing and token for your primary mailbox (or `inbox`) without initializing consent.
   * Read exclusions separately with settings() and excludedThreads(). Handles do not fetch CRM records or email content. With the gate off a legacy
   * member gets no editable token; existing consent withdrawal still uses setConsent(false).
   *
   * @readonly
   */
  async get(inbox?: Link): Promise<CrmEmailPolicy> {
    const state = unwrap(
      await this.client.storage.getCrmEmailPolicy(
        inbox ? { query: { link_id: inbox.id } } : undefined,
      ),
    );
    const target = state.link_id
      ? Link.byId(this.client, state.link_id)
      : inbox;
    return {
      authoringAvailable: state.authoring_available,
      effect: state.effect,
      enabled: state.enabled,
      inbox: target,
      mailboxEmail: state.mailbox_email ?? undefined,
      mode: state.mode,
      ownerKind: state.owner_kind ?? 'member',
      revision:
        state.revision == null
          ? undefined
          : CrmEmailRuleRevision.forInbox(this.client, state.revision, target),
      rules: state.rules ? emailRules(this.client, state.rules) : undefined,
      token: state.token ?? undefined,
    };
  }

  /**
   * Validate and normalize rules for your primary mailbox (or `inbox`) without sharing mail; warnings refer to the returned canonical list.
   * Contact/company targets resolve live; a hidden or deleted target may be inactive.
   * Validation is not a grant or capacity reservation. Activation repeats the same live-expansion
   * resource check; a named limit error leaves sharing unchanged. Server limits and field errors are preserved.
   *
   * @readonly
   */
  async validateRules(
    rules: CrmEmailRuleSet,
    inbox?: Link,
  ): Promise<CrmEmailRuleValidation> {
    const result = unwrap(
      await this.client.storage.validateCrmEmailRules({
        body: emailRulesBody(rules),
        ...(inbox ? { query: { link_id: inbox.id } } : {}),
      }),
    );
    return {
      rules: emailRules(this.client, result.rules),
      effect: result.effect,
      broadRuleIndices: result.broad_rule_indices,
      inactiveRuleIndices: result.inactive_rule_indices,
    };
  }

  /**
   * List the companies and people your primary mailbox (or `inbox`) recently corresponded with,
   * grouped by domain, to choose what to share. Reads the last 90 days within fixed caps, leaves
   * out your own team's, personal-provider and blocked domains, withheld threads and threads kept
   * out of CRM, and changes nothing. A 503 means the read ran out of time; retry.
   *
   * @readonly
   */
  async correspondents(inbox?: Link): Promise<CrmEmailCorrespondents> {
    const result = unwrap(
      await this.client.storage.listCrmEmailCorrespondents(
        inbox ? { query: { link_id: inbox.id } } : {},
      ),
    );
    return {
      inbox: Link.byId(this.client, result.link_id),
      since: result.since,
      domains: result.domains.map((domain) => ({
        domain: domain.domain,
        group: domain.group,
        lastInteraction: domain.last_interaction,
        people: domain.people.map((person) => ({
          email: person.email,
          name: person.name ?? undefined,
          lastInteraction: person.last_interaction,
        })),
        totalPeople: domain.total_people,
      })),
      totalDomains: result.total_domains,
    };
  }

  /**
   * Activate a complete replacement directly as the member; this shares eligible past and future whole threads.
   * One matching participant includes the whole thread, but only people matching a
   * selected address, contact, domain or company become or update CRM records from
   * this mailbox; other participants, and thread selectors, create none. Contacts and companies
   * resolve live, while private threads and other exclusions always win. An empty
   * list selects nothing. Previously created CRM records remain after narrowing.
   * Ordinary member-authorized agents may activate without a separate human
   * confirmation; restricted credentials and rollout gates still apply.
   * Reuse the same key, token and rules only for an exact retry. On 409 inspect and
   * decide again; never refresh the token automatically or retry the old decision.
   * A named resource-limit error refuses this replacement without changing sharing.
   * Later live growth can exceed the same limits and fail Team email reads; withdrawal stays available.
   * A replayed result records the original commit, not current sharing.
   *
   * @destructive
   * @idempotent
   */
  async replaceRules(
    rules: CrmEmailRuleSet,
    options: CrmEmailPolicyWriteOptions,
  ): Promise<CrmEmailPolicyResult> {
    return this.changePolicy(
      { action: 'replace_rules', rules: emailRulesBody(rules) },
      options,
    );
  }

  /**
   * Share all eligible past and future mail using the observed token; exclusions still win and the rollout gate still applies.
   * This replaces selected scope. Never refresh a stale token or retry an old
   * decision after 409. Exact retries reuse the same idempotency key and token.
   *
   * @destructive
   * @idempotent
   */
  async enableAll(
    options: CrmEmailPolicyWriteOptions,
  ): Promise<CrmEmailPolicyResult> {
    return this.changePolicy({ action: 'enable_all' }, options);
  }

  /**
   * Withdraw your contribution using the observed token; CRM records and eligible teammate copies remain.
   * Modern withdrawal remains available when authoring is disabled. Legacy members
   * without a token use setConsent(false). No automatic token refresh or conflict retry.
   *
   * @destructive
   * @idempotent
   */
  async withdraw(
    options: CrmEmailPolicyWriteOptions,
  ): Promise<CrmEmailPolicyResult> {
    return this.changePolicy({ action: 'withdraw' }, options);
  }

  private async changePolicy(
    change: EmailPolicyChange,
    options: CrmEmailPolicyWriteOptions,
  ): Promise<CrmEmailPolicyResult> {
    rejectUnknownOptions('email privacy change', options, {
      ifPolicy: true,
      idempotencyKey: true,
      inbox: true,
    });
    const result = unwrap(
      await this.client.storage.updateCrmEmailPolicy({
        body: {
          change,
          if_policy: options.ifPolicy,
          request_id: options.idempotencyKey,
          ...(options.inbox ? { link_id: options.inbox.id } : {}),
        },
      }),
    );
    return {
      auditEventId: result.audit_event_id,
      effect: result.effect,
      enabled: result.enabled,
      mode: result.mode,
      replayed: result.replayed,
      revision:
        result.revision == null
          ? undefined
          : CrmEmailRuleRevision.forInbox(
              this.client,
              result.revision,
              options.inbox,
            ),
      token: result.token,
    };
  }

  /**
   * Start a bounded count preview without activating consent; first inspect the current slot with preview(inbox?).
   * Pass that exact handle as ifPreview, or omit it only when no preview exists.
   * The policy token must come from the decision's inspection. No automatic retry
   * on conflicts or throttling. Counts cover only that mailbox's copies; only a
   * complete result is exact. Work is capped at 10,000 raw threads and five minutes.
   *
   * @readonly
   */
  async previewRules(
    rules: CrmEmailRuleSet,
    options: {
      ifPolicy: CrmEmailPolicyToken;
      ifPreview?: CrmEmailRulePreview;
      inbox?: Link;
    },
  ): Promise<CrmEmailRulePreview> {
    rejectUnknownOptions('email privacy preview', options, {
      ifPolicy: true,
      ifPreview: true,
      inbox: true,
    });
    return CrmEmailRulePreview.from(
      this.client,
      unwrap(
        await this.client.storage.previewCrmEmailRules({
          body: {
            rules: emailRulesBody(rules),
            if_policy: options.ifPolicy,
            if_preview_id: options.ifPreview?.id ?? null,
            ...(options.inbox ? { link_id: options.inbox.id } : {}),
          },
        }),
      ),
      options.inbox,
    );
  }

  /**
   * Inspect the current preview slot for your primary mailbox (or `inbox`) without starting work; retain its handle before requesting replacement.
   *
   * @readonly
   */
  async preview(inbox?: Link): Promise<CrmEmailRulePreview | undefined> {
    const record = unwrap(
      await this.client.storage.getCrmEmailRulePreview(
        inbox ? { query: { link_id: inbox.id } } : undefined,
      ),
    );
    return record
      ? CrmEmailRulePreview.from(this.client, record, inbox)
      : undefined;
  }

  /**
   * Iterate audit history lazily, fifty events per page, for your primary mailbox or `inbox`.
   * `maxItems` caps the total, and rule definitions are separate revision handles. Agent and session handles identify verified provenance and never fetch their content automatically.
   *
   * @readonly
   */
  history(
    opts?: IterationOptions & { inbox?: Link },
  ): AsyncGenerator<CrmEmailPolicyHistoryEvent> {
    const inbox = opts?.inbox;
    return iterate('crm.emailPrivacy.history', opts, { inbox: true }, () =>
      this.historyEvents(inbox),
    );
  }

  private historyEvents(
    inbox?: Link,
  ): AsyncGenerator<CrmEmailPolicyHistoryEvent> {
    return paginate(async (before) => {
      const page = unwrap(
        await this.client.storage.listCrmEmailPolicyHistory({
          query: {
            before,
            ...(inbox ? { link_id: inbox.id } : {}),
          },
        }),
      );
      return {
        nextCursor: page.next_cursor,
        items: page.events.map((event): CrmEmailPolicyHistoryEvent => {
          const eventInbox = Link.byId(this.client, event.link_id);
          return {
            id: event.entry.event_id,
            action: event.entry.action,
            actorKind: event.entry.actor_kind,
            actor: event.actor_user_id
              ? User.byId(this.client, event.actor_user_id)
              : undefined,
            agent: event.entry.agent_id
              ? Agent.byId(this.client, event.entry.agent_id)
              : undefined,
            agentSession: event.entry.agent_session_id
              ? AgentSession.byId(this.client, event.entry.agent_session_id)
              : undefined,
            createdAt: event.created_at,
            inbox: eventInbox,
            consentIncarnation: event.consent_incarnation ?? undefined,
            policyVersion: event.policy_version,
            previousRevision:
              event.entry.previous_revision == null
                ? undefined
                : CrmEmailRuleRevision.forInbox(
                    this.client,
                    event.entry.previous_revision,
                    inbox ?? eventInbox,
                  ),
            nextRevision:
              event.entry.next_revision == null
                ? undefined
                : CrmEmailRuleRevision.forInbox(
                    this.client,
                    event.entry.next_revision,
                    inbox ?? eventInbox,
                  ),
            details: event.entry.details,
          };
        }),
      };
    });
  }

  /**
   * Read current mailbox consent and personal/team domain exclusions without changing sharing.
   * Use get() for selected rules and their token, and excludedThreads() for private exceptions.
   *
   * @readonly
   */
  async settings(): Promise<CrmEmailPrivacySettings> {
    const settings = unwrap(await this.client.storage.getCrmEmailPrivacy());
    if (!('personal_domains' in settings))
      throw new MacroError('Expected full CRM email privacy settings.');
    return this.privacySettings(settings);
  }

  /**
   * Change all-mail consent for a mailbox; policies with a token use enableAll or withdraw instead.
   * Enabling requires the exact inbox chosen (primary, secondary, or a promoted shared inbox the caller can manage)
   * and shares all eligible past and future mail. Disabling omits inbox to stop the primary mailbox,
   * or passes the target inbox. This API never activates selected rules or bypasses rollout gates.
   *
   * @destructive
   * @idempotent
   */
  async setConsent(
    enabled: boolean,
    inbox?: Link,
  ): Promise<CrmEmailPrivacySettings> {
    if (enabled && !inbox)
      throw new MacroError('Choose an inbox before enabling contribution.');
    return this.changePrivacy({
      action: 'set_consent',
      enabled,
      link_id: inbox?.id,
    });
  }

  /**
   * Exclude a domain from your contributions retroactively; existing CRM records remain.
   * Team-wide domain controls remain on crm.blockDomain/unblockDomain.
   *
   * @destructive
   * @idempotent
   */
  async blockDomain(domain: string): Promise<CrmEmailPrivacySettings> {
    return this.changePrivacy({
      action: 'add_domain',
      scope: 'personal',
      domain,
    });
  }

  /**
   * Remove your domain exclusion; consent, selected rules and all other exclusions still apply.
   *
   * @write
   * @idempotent
   */
  async unblockDomain(domain: string): Promise<CrmEmailPrivacySettings> {
    return this.changePrivacy({
      action: 'remove_domain',
      scope: 'personal',
      domain,
    });
  }

  /**
   * Set or clear your private thread exception; another member's eligible copy is unaffected.
   * Only your mailbox-local thread may be changed. Clearing does not itself opt
   * anything in. The existing thread-exclusion rollout gate remains enforced.
   *
   * @destructive
   * @idempotent
   */
  async setThreadExcluded(
    thread: EmailThread,
    excluded: boolean,
  ): Promise<CrmEmailPrivacySettings> {
    return this.changePrivacy({
      action: 'set_thread_exclusion',
      thread_id: thread.id,
      excluded,
    });
  }

  /**
   * Iterate only your private thread exceptions lazily; `maxItems` caps the total. Subjects come from your own mailbox.
   *
   * @readonly
   */
  excludedThreads(
    opts?: IterationOptions,
  ): AsyncGenerator<CrmExcludedEmailThread> {
    return iterate('crm.emailPrivacy.excludedThreads', opts, {}, () =>
      this.excludedThreadPages(),
    );
  }

  private excludedThreadPages(): AsyncGenerator<CrmExcludedEmailThread> {
    return paginate(async (after) => {
      const page = unwrap(
        await this.client.storage.listCrmExcludedEmailThreads({
          query: { after },
        }),
      );
      return {
        nextCursor: page.next_cursor,
        items: page.threads.map((entry) => ({
          thread: EmailThread.byId(this.client, entry.thread_id),
          inbox: Link.byId(this.client, entry.link_id),
          subject: entry.subject ?? undefined,
        })),
      };
    });
  }

  private async changePrivacy(
    change: EmailPrivacyChange,
  ): Promise<CrmEmailPrivacySettings> {
    return this.privacySettings(
      unwrap(await this.client.storage.updateCrmEmailPrivacy({ body: change })),
    );
  }

  private privacySettings(
    settings: EmailPrivacySettings,
  ): CrmEmailPrivacySettings {
    return {
      enabled: settings.enabled,
      inbox: settings.mailbox_link_id
        ? Link.byId(this.client, settings.mailbox_link_id)
        : undefined,
      mailboxEmail: settings.mailbox_email ?? undefined,
      mailboxes: (settings.mailboxes ?? []).map((mailbox) => ({
        inbox: Link.byId(this.client, mailbox.link_id),
        email: mailbox.email_address,
        isPrimary: mailbox.is_primary,
        enabled: mailbox.enabled,
        mode: mailbox.mode,
        canEnable: mailbox.can_enable,
      })),
      sharedInboxes: (settings.shared_inboxes ?? []).map((shared) => ({
        inbox: Link.byId(this.client, shared.link_id),
        email: shared.email_address,
        enabled: shared.enabled,
        mode: shared.mode,
        isConnected: shared.is_connected,
        canManage: shared.can_manage,
        canStop: shared.can_stop,
      })),
      multiInboxAvailable: settings.multi_inbox_available ?? false,
      personalDomains: settings.personal_domains,
      teamDomains: settings.team_domains,
      personalDomainWarnings: settings.personal_domain_warnings,
      teamDomainWarnings: settings.team_domain_warnings,
      canRemoveTeamDomains: settings.can_remove_team_domains,
    };
  }
}
