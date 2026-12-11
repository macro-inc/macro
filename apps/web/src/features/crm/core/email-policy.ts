/** Canonical selector definitions are editable JSON, not expanded identities. */
export type EmailRuleSet = {
  schema_version: number;
  include: (
    | { kind: 'thread'; thread_id: string }
    | { kind: 'address'; address: string }
    | { kind: 'contact'; contact_id: string }
    | { kind: 'domain'; domain: string }
    | { kind: 'company'; company_id: string }
  )[];
};

/** An observed decision, never an authorization credential or refresh token. */
export type EmailPolicyToken =
  | { kind: 'legacy'; fingerprint: string }
  | {
      kind: 'policy';
      authority_fingerprint: string;
      consent_incarnation: string;
      policy_version: number;
    };

export type EmailConsentOwnerKind = 'member' | 'shared';

export type EmailPolicyView = {
  authoring_available: boolean;
  enabled: boolean;
  mode: 'all' | 'selected';
  owner_kind?: EmailConsentOwnerKind;
  effect: string;
  link_id?: string | null;
  mailbox_email?: string | null;
  revision?: number | null;
  rules?: EmailRuleSet | null;
  token?: EmailPolicyToken | null;
};

export type EmailSharingMode = 'all' | 'selected' | 'off';

/** Which sharing option is currently in use for this mailbox. */
export function emailSharingMode(
  policy: Pick<EmailPolicyView, 'enabled' | 'mode'> | undefined
): EmailSharingMode {
  if (!policy?.enabled) return 'off';
  return policy.mode === 'selected' ? 'selected' : 'all';
}

/** The position, from 1, of the first included rule without a kind. */
export function firstRuleWithoutKind(definition: unknown): number | undefined {
  if (typeof definition !== 'object' || definition === null) return undefined;
  if (!('include' in definition) || !Array.isArray(definition.include))
    return undefined;

  const index = definition.include.findIndex(
    (rule: unknown) =>
      typeof rule !== 'object' ||
      rule === null ||
      !('kind' in rule) ||
      typeof rule.kind !== 'string'
  );
  return index === -1 ? undefined : index + 1;
}

export type EmailPolicyCommand = {
  change:
    | { action: 'replace_rules'; rules: EmailRuleSet }
    | { action: 'enable_all' }
    | { action: 'withdraw' };
  if_policy: EmailPolicyToken;
  link_id?: string | null;
  request_id: string;
};

export type EmailPolicyOutcome = {
  audit_event_id: string;
  effect: string;
  enabled: boolean;
  mode: 'all' | 'selected';
  replayed: boolean;
  revision?: number | null;
  token: EmailPolicyToken;
};

export type EmailRuleValidation = {
  rules: EmailRuleSet;
  effect: string;
  broad_rule_indices: number[];
  inactive_rule_indices: number[];
};

export type EmailPolicyAudit = {
  actor_user_id?: string | null;
  created_at: string;
  link_id: string;
  policy_version: number;
  consent_incarnation?: string | null;
  entry: {
    action:
      | 'rules_activated'
      | 'all_mail_enabled'
      | 'withdrawn'
      | 'mailbox_revoked'
      | 'live_targets_changed'
      | 'records_merged'
      | 'stopped_by_admin';
    actor_kind: 'member' | 'agent' | 'api' | 'system';
    event_id: string;
    agent_id?: string | null;
    agent_session_id?: string | null;
    next_revision?: number | null;
    previous_revision?: number | null;
    details: unknown;
  };
};

export type EmailPolicyHistory = {
  events: EmailPolicyAudit[];
  next_cursor?: string | null;
};

export type EmailPolicyRevision = {
  revision: number;
  created_at: string;
  link_id: string;
  rules: EmailRuleSet;
};

export type EmailPreviewRequest = {
  if_policy: EmailPolicyToken;
  if_preview_id?: string | null;
  link_id?: string | null;
  rules: EmailRuleSet;
};

export type EmailPreviewView = {
  preview_id: string;
  context_id: string;
  created_at: string;
  expires_at: string;
  as_of?: string | null;
  scanned_threads: number;
  status:
    | 'pending'
    | 'running'
    | 'complete'
    | 'partial'
    | 'cancelled'
    | 'stale';
  counts: {
    current?: number;
    proposed?: number;
    added?: number;
    removed?: number;
    retained?: number;
    denied?: number;
  };
};
