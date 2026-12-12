import { t } from '@app/lib/i18n';
import { statusError } from '@core/util/safeFetch';
import { match, P } from 'ts-pattern';
import { dssFetch } from './client';
import { errorBody } from './databases';
import type { EmailCorrespondents } from './generated/schemas/emailCorrespondents';
import type { EmailPolicyCommand } from './generated/schemas/emailPolicyCommand';
import type { EmailPolicyHistory } from './generated/schemas/emailPolicyHistory';
import type { EmailPolicyOutcome } from './generated/schemas/emailPolicyOutcome';
import type { EmailPolicyRevision } from './generated/schemas/emailPolicyRevision';
import type { EmailPolicyView } from './generated/schemas/emailPolicyView';
import type { EmailPreviewRequest } from './generated/schemas/emailPreviewRequest';
import type { EmailPreviewView } from './generated/schemas/emailPreviewView';
import type { EmailRuleValidation } from './generated/schemas/emailRuleValidation';

/** Preserve bounded validation/limit refusals, including rate and size limits. */
export async function emailPolicyError(response: Response) {
  const fallback = statusError(response.status);
  if (response.status < 400 || response.status >= 500) return fallback;
  const { body } = await errorBody(response);
  return match(body)
    .with({ message: P.string }, ({ message }) => ({
      ...fallback,
      message: message || fallback.message,
    }))
    .otherwise(() =>
      response.status === 422
        ? { ...fallback, message: t('crm.policyInvalidJson') }
        : fallback
    );
}

const POLICY_PATH = '/crm/email-privacy/policy';

function withQuery(path: string, params: Record<string, string | undefined>) {
  const entries = Object.entries(params).filter(
    (entry): entry is [string, string] => entry[1] !== undefined
  );
  if (entries.length === 0) return path;
  return `${path}?${new URLSearchParams(entries)}`;
}

export const crmEmailPolicyClient = {
  get: (signal?: AbortSignal, linkId?: string) =>
    dssFetch<EmailPolicyView>(withQuery(POLICY_PATH, { link_id: linkId }), {
      signal,
    }),
  // Send the original JSON: the server must see unknown fields and report
  // canonicalization/limit failures rather than a client silently dropping them.
  validate: (json: string, signal?: AbortSignal, linkId?: string) =>
    dssFetch<EmailRuleValidation>(
      withQuery(`${POLICY_PATH}/validate`, { link_id: linkId }),
      {
        method: 'POST',
        body: json,
        signal,
        errorResponseHandler: emailPolicyError,
      }
    ),
  replace: (body: EmailPolicyCommand) =>
    dssFetch<EmailPolicyOutcome>(POLICY_PATH, {
      method: 'PUT',
      body: JSON.stringify(body),
      errorResponseHandler: emailPolicyError,
    }),
  correspondents: (signal?: AbortSignal, linkId?: string) =>
    dssFetch<EmailCorrespondents>(
      withQuery(`${POLICY_PATH}/correspondents`, { link_id: linkId }),
      { signal }
    ),
  history: (before?: string, signal?: AbortSignal, linkId?: string) =>
    dssFetch<EmailPolicyHistory>(
      withQuery(`${POLICY_PATH}/history`, { before, link_id: linkId }),
      { signal }
    ),
  revision: (revision: number, signal?: AbortSignal, linkId?: string) =>
    dssFetch<EmailPolicyRevision | null>(
      withQuery(`${POLICY_PATH}/revisions/${revision}`, { link_id: linkId }),
      {
        signal,
      }
    ),
  preview: (signal?: AbortSignal, linkId?: string) =>
    dssFetch<EmailPreviewView | null>(
      withQuery(`${POLICY_PATH}/preview`, { link_id: linkId }),
      { signal }
    ),
  startPreview: (body: EmailPreviewRequest, signal?: AbortSignal) =>
    dssFetch<EmailPreviewView>(`${POLICY_PATH}/preview`, {
      method: 'POST',
      body: JSON.stringify(body),
      signal,
      errorResponseHandler: emailPolicyError,
    }),
  cancelPreview: (id: string, signal?: AbortSignal, linkId?: string) =>
    dssFetch(
      withQuery(`${POLICY_PATH}/preview/${encodeURIComponent(id)}`, {
        link_id: linkId,
      }),
      {
        method: 'DELETE',
        signal,
        errorResponseHandler: emailPolicyError,
      }
    ),
};
