import {
  contactRoleText,
  linkedinProfileUrl,
  type NewContact,
} from './contact';
import {
  type PhoneCountryCode,
  type PhoneNumberProblem,
  phoneNumberProblem,
  toE164PhoneNumber,
} from './phone';
import type { RecordPrivacy } from './record-privacy';

/** A new person's optional details as the dialog holds them while typing. */
export type NewContactDraft = {
  role: string;
  linkedin: string;
  /** Left out while phone numbers are off for the team. */
  phone?: { country: PhoneCountryCode; value: string };
};

export type NewContactProblems = {
  linkedin: boolean;
  phone: PhoneNumberProblem | undefined;
};

/** What's wrong with a draft's details, checked as the record checks its own edits. */
export function newContactProblems(draft: NewContactDraft): NewContactProblems {
  const linkedin = draft.linkedin.trim();
  const phone = draft.phone;
  return {
    linkedin: linkedin !== '' && linkedinProfileUrl(linkedin) === undefined,
    phone:
      phone && phone.value.trim() !== ''
        ? phoneNumberProblem(phone.value, phone.country)
        : undefined,
  };
}

/**
 * The details a person is created with, blank ones left out, or undefined
 * while any of them is wrong.
 */
export function newContactDetails(
  draft: NewContactDraft
): Pick<NewContact, 'role' | 'linkedinUrl' | 'phones'> | undefined {
  const problems = newContactProblems(draft);
  if (problems.linkedin || problems.phone) return undefined;
  const role = contactRoleText(draft.role);
  const linkedinUrl = draft.linkedin.trim();
  const phone = draft.phone;
  const number =
    phone && phone.value.trim() !== ''
      ? toE164PhoneNumber(phone.value, phone.country)
      : undefined;
  if (phone && phone.value.trim() !== '' && !number) return undefined;
  return {
    ...(role ? { role } : {}),
    ...(linkedinUrl ? { linkedinUrl } : {}),
    ...(number ? { phones: [number] } : {}),
  };
}

/**
 * Who a new person is created for. One at a private company follows it, so
 * their own choice isn't sent; nor is it while private records are off.
 */
export function newContactVisibility(input: {
  chosen: RecordPrivacy;
  privateRecords: boolean;
  companyPrivate: boolean;
}): RecordPrivacy {
  if (!input.privateRecords || input.companyPrivate) return 'team';
  return input.chosen;
}
