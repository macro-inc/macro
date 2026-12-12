import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import type { Result } from '../types';

/**
 * Common error messages for consistency
 * Organized by category: properties, options, validation
 */
export const ERROR_MESSAGES = {
  // Property operations
  get PROPERTY_FETCH() {
    return t('taskProperties.errorPropertyFetch');
  },
  get PROPERTY_SAVE() {
    return t('taskProperties.errorPropertySave');
  },
  get PROPERTY_DELETE() {
    return t('taskProperties.errorPropertyDelete');
  },
  get PROPERTY_ADD() {
    return t('taskProperties.errorPropertyAdd');
  },
  get PROPERTY_CREATE() {
    return t('taskProperties.errorPropertyCreate');
  },
  get PROPERTY_NAME_TAKEN() {
    return t('taskProperties.errorPropertyNameTaken');
  },

  // Option operations
  get OPTION_FETCH() {
    return t('taskProperties.errorOptionFetch');
  },
  get OPTION_ADD() {
    return t('taskProperties.errorOptionAdd');
  },
  get OPTION_CREATE() {
    return t('taskProperties.errorOptionCreate');
  },

  // Validation
  get VALIDATION_REQUIRED() {
    return t('taskProperties.errorRequired');
  },
  get VALIDATION_DUPLICATE() {
    return t('taskProperties.errorDuplicate');
  },
  get VALIDATION_MIN_OPTIONS() {
    return t('taskProperties.errorMinOptions');
  },
};

/** Why a property can't be created under a built-in property's name. */
export function builtInNameMessage(builtInName: string): string {
  return t('taskProperties.builtInName', { name: builtInName });
}

/**
 * Handles property operation errors consistently
 * - Logs error to console
 * - Shows toast notification to user
 * - Returns boolean indicating success/failure
 *
 * @param result - Result from property operation
 * @param errorMessage - User-friendly error message
 * @param context - Context for error logging (e.g., function name)
 * @returns true if operation succeeded, false otherwise
 */
function _handlePropertyError(
  result: Result<unknown>,
  errorMessage: string,
  context: string
): boolean {
  if (result.ok) {
    return true;
  }

  console.error(`${context}:`, result.error, errorMessage);
  toast.failure(errorMessage);
  return false;
}
