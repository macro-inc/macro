import type { ResultError } from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import type { Result } from 'neverthrow';
import type { Accessor } from 'solid-js';
import type {
  EmailPolicyAudit,
  EmailPolicyCommand,
  EmailPolicyHistory,
  EmailPolicyOutcome,
  EmailPolicyRevision,
  EmailPolicyToken,
  EmailPolicyView,
  EmailPreviewRequest,
  EmailPreviewView,
  EmailRuleSet,
  EmailRuleValidation,
} from '../core/email-policy';
import type { RuleRewriteError } from '../core/email-rule-rewrite';
import type {
  CorrespondentsRead,
  MailCorrespondent,
} from '../core/email-share-picker';
import type { CrmQuery } from './crm-sources';

export type {
  EmailPolicyAudit,
  EmailPolicyCommand,
  EmailPolicyHistory,
  EmailPolicyOutcome,
  EmailPolicyRevision,
  EmailPolicyToken,
  EmailPolicyView,
  EmailPreviewView,
  EmailRuleSet,
  EmailRuleValidation,
};

export type EmailPolicyResult<T> = Promise<Result<T, ResultError[]>>;

/** Owner-scoped capabilities; reads never initialize consent. */
export type EmailPolicySource = {
  scope: Accessor<string | undefined>;
  query: CrmQuery<EmailPolicyView>;
  createRuleName(
    rule: EmailRuleSet['include'][number]
  ): Accessor<string | undefined>;
  createPreview(active: Accessor<boolean>): CrmQuery<EmailPreviewView | null>;
  /** The mailbox's recent correspondents by domain, read while `active`. */
  createCorrespondents(active: Accessor<boolean>): CrmQuery<CorrespondentsRead>;
  /** People the member wrote to anywhere in their mail, matching `query`. */
  createCorrespondentSearch(
    query: Accessor<string>
  ): Accessor<readonly MailCorrespondent[]>;
  read(): EmailPolicyResult<EmailPolicyView>;
  validate(json: string): EmailPolicyResult<EmailRuleValidation>;
  /** `rules` changed as `instruction` asks, by Macro. Never saves. */
  rewrite(input: {
    instruction: string;
    rules: EmailRuleSet;
    parent: Span;
  }): Promise<Result<EmailRuleSet, RuleRewriteError>>;
  change(command: EmailPolicyCommand): EmailPolicyResult<EmailPolicyOutcome>;
  preview(): EmailPolicyResult<EmailPreviewView | null>;
  startPreview(input: EmailPreviewRequest): EmailPolicyResult<EmailPreviewView>;
  cancelPreview(id: string): EmailPolicyResult<void>;
  history(before?: string): EmailPolicyResult<EmailPolicyHistory>;
  revision(revision: number): EmailPolicyResult<EmailPolicyRevision | null>;
};
