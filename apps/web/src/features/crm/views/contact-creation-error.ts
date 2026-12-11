import { ThrownResultError } from '@core/util/result';

/** Why a person wasn't created, in words for the dialog that tried. */
export function contactCreationError(cause: unknown, admin: boolean): string {
  if (cause instanceof ThrownResultError) {
    // Only admins and owners restore, and no other admin sees a member's
    // private company, so a member is not told to restore it.
    if (cause.errors.some((e) => e.code === 'COMPANY_ARCHIVED')) {
      return admin
        ? 'Their company is archived. Restore it first.'
        : 'Their company is archived.';
    }
    if (cause.errors.some((e) => e.code === 'CONFLICT')) {
      return 'A contact with this email already exists.';
    }
    if (cause.errors.some((e) => e.code === 'FORBIDDEN')) {
      return "CRM isn't enabled for your team.";
    }
    if (cause.errors.some((e) => e.code === 'BAD_REQUEST')) {
      return 'Check the name and email, then try again.';
    }
  }
  return 'Failed to create contact. Try again.';
}
