import { t } from '@app/lib/i18n';
import type {
  ContractsError,
  DocumentError,
} from '../../context/contracts-context';

/**
 * What to tell someone whose change was refused. A refusal they can act on
 * says how; anything else gets `fallback`, the surface's own words.
 */
export function failureText(
  error: ContractsError,
  fallback: string = t('contracts.actionFailed')
): string {
  if (error.kind === 'rate_limited') return t('contracts.rateLimited');
  if (error.kind === 'invalid') return t('contracts.invalidInput');
  return fallback;
}

/** Why a file could not be taken as a document of a packet. */
export function documentFailureText(
  error: DocumentError,
  name: string
): string {
  if (error.kind === 'not_pdf') return t('contracts.onlyPdfNamed', { name });
  if (error.kind === 'too_large') {
    return t('contracts.documentTooLargeNamed', { name });
  }
  return t('contracts.documentUnreadableNamed', { name });
}
