import type { SubmittedAnswer } from './answers';
import type { FormCellValue } from './form-model';

export const DEMO_FORM_ID = '01a25258-3fe6-7267-8c8a-8eb015c51852';
export const DEMO_WORK_EMAIL_QUESTION_ID =
  '01a25258-7a04-72da-8586-44f3ed701c6f';
const DEMO_NAME_QUESTION_ID = '01a256b4-b789-75bf-a44c-8de4620ce2be';
const DEMO_TOOLS_QUESTION_ID = '01a256b4-b789-75bf-a44c-93dfdaba8237';
const DEMO_TOOLS_BOOKING_QUESTION_ID = '7e6d1d9b-8ec6-496e-8d22-186bdc646d88';
export const DEMO_BOOKING_TARGET = {
  profileId: '6de4003c-15e4-549f-b5a9-0e930bbf56e4',
  eventTypeId: 'f58de8a4-6f61-4645-b650-2b8c4877458d',
};
const personalDomains = new Set([
  '126.com',
  '163.com',
  'aol.com',
  'att.net',
  'bellsouth.net',
  'btinternet.com',
  'charter.net',
  'comcast.net',
  'cox.net',
  'daum.net',
  'duck.com',
  'earthlink.net',
  'fastmail.com',
  'free.fr',
  'gmail.com',
  'gmx.com',
  'gmx.de',
  'gmx.net',
  'googlemail.com',
  'hey.com',
  'hotmail.co.uk',
  'hotmail.com',
  'hotmail.fr',
  'icloud.com',
  'laposte.net',
  'live.com',
  'mac.com',
  'mail.com',
  'mail.ru',
  'me.com',
  'msn.com',
  'naver.com',
  'orange.fr',
  'outlook.com',
  'pm.me',
  'privaterelay.appleid.com',
  'proton.me',
  'protonmail.com',
  'qq.com',
  'rediffmail.com',
  'rocketmail.com',
  'sbcglobal.net',
  'seznam.cz',
  'sina.com',
  'sky.com',
  't-online.de',
  'tuta.com',
  'tutanota.com',
  'verizon.net',
  'wanadoo.fr',
  'web.de',
  'yahoo.co.in',
  'yahoo.co.uk',
  'yahoo.com',
  'yahoo.fr',
  'yandex.com',
  'yandex.ru',
  'ymail.com',
  'zoho.com',
  'example.com',
  'example.net',
  'example.org',
  'mailinator.com',
  'yopmail.com',
  'guerrillamail.com',
  '10minutemail.com',
]);
const evaluationReasons = new Set([
  '01a25289-9e72-7599-97ab-3345c6556842',
  '01a25289-9e72-7599-97ab-372e5656ff3b',
  '01a25289-9e72-7599-97ab-3abd9977b800',
  '01a25289-9e72-7599-97ab-41b4201f6680', // Just exploring
]);
const evaluationSizes = new Set([
  '01a25284-06a2-72dc-a346-2ea3f47a2d78', // 2–4
  '01a25284-06a2-72dc-a346-30d2addb8c2c',
  '01a25284-06a2-72dc-a346-3435f2ffcae7',
  '01a25284-06a2-72dc-a346-38d6b3818bae',
]);

function selected(
  answers: SubmittedAnswer[],
  question: string,
  options: Set<string>
) {
  const choice = answers.find((answer) => answer.question === question)?.value;
  return (
    choice?.type === 'options' &&
    choice.value.some((option) => 'id' in option && options.has(option.id))
  );
}

function textAnswer(answers: SubmittedAnswer[], question: string) {
  const value = answers.find((answer) => answer.question === question)?.value;
  return value?.type === 'text' ? value.value.trim() : '';
}

/** The booking uses the saved intake details within the same page. */
export function demoBookingGuest(answers: SubmittedAnswer[]) {
  const name = textAnswer(answers, DEMO_NAME_QUESTION_ID);
  const email = textAnswer(answers, DEMO_WORK_EMAIL_QUESTION_ID);
  const tools = textAnswer(answers, DEMO_TOOLS_QUESTION_ID);
  if (!name || !email || !tools) return undefined;
  return {
    name,
    email,
    answers: { [DEMO_TOOLS_BOOKING_QUESTION_ID]: tools },
  };
}

/** Match the booking service's limits before accepting intake details. */
export function demoAnswerProblem(
  question: string,
  answer: FormCellValue | undefined
) {
  if (answer?.type !== 'text' || !answer.value.trim()) return undefined;
  const value = answer.value;
  if (question === DEMO_WORK_EMAIL_QUESTION_ID && !demoEmailDomain(value))
    return 'Enter a valid email address.';
  if (
    question === DEMO_NAME_QUESTION_ID &&
    new TextEncoder().encode(value.trim()).length > 200
  )
    return 'Enter a shorter name.';
  if (
    question === DEMO_TOOLS_QUESTION_ID &&
    new TextEncoder().encode(value.trim()).length > 4000
  )
    return 'Shorten your tools answer.';
  return undefined;
}

/** The domain of a valid email address, before booking eligibility checks. */
function demoEmailDomain(email: string): string | undefined {
  const address = email.trim();
  const match = /^([a-z0-9!#$%&'*+/=?^_`{|}~.-]{1,64})@([a-z0-9.-]+)$/i.exec(
    address
  );
  if (!match || address.length > 254) return undefined;
  const [, localPart, host] = match;
  if (
    localPart.startsWith('.') ||
    localPart.endsWith('.') ||
    localPart.includes('..')
  )
    return undefined;
  const domain = host.toLowerCase();
  const labels = domain.split('.');
  if (
    labels.length < 2 ||
    !labels.every((label) =>
      /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(label)
    )
  )
    return undefined;
  return domain;
}

/** Fail to the saved receipt if the company domain cannot receive mail. */
export async function qualifiesForDemo(
  answers: SubmittedAnswer[],
  resolve: typeof fetch = fetch
) {
  if (
    !selected(
      answers,
      '01a25289-ca76-744c-aa09-b215b74c810e',
      evaluationReasons
    ) ||
    !selected(answers, '01a25284-076d-7778-ac4e-dec1b91de390', evaluationSizes)
  )
    return false;
  const domain = demoEmailDomain(
    textAnswer(answers, DEMO_WORK_EMAIL_QUESTION_ID)
  );
  if (!domain) return false;
  const labels = domain.split('.');
  if (
    labels.some((_, index) =>
      personalDomains.has(labels.slice(index).join('.'))
    )
  )
    return false;
  try {
    const url = new URL('https://dns.google/resolve');
    url.search = new URLSearchParams({ name: domain, type: 'MX' }).toString();
    const response = await resolve(url, {
      signal: AbortSignal.timeout(3000),
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
    });
    if (!response.ok) return false;
    const records = await response.json();
    return (
      records.Status === 0 &&
      Array.isArray(records.Answer) &&
      records.Answer.some(
        (record: { type: number; data: string }) =>
          record.type === 15 &&
          /^\d+\s+[a-z0-9][a-z0-9.-]*\.?$/i.test(record.data)
      )
    );
  } catch {
    return false;
  }
}
