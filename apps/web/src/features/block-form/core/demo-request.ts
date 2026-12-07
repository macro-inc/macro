import type { SubmittedAnswer } from './answers';

export const DEMO_FORM_ID = '01a25258-3fe6-7267-8c8a-8eb015c51852';
export const DEMO_EVENT_PATH =
  '/app/book/6de4003c-15e4-549f-b5a9-0e930bbf56e4/macro-demo';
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
]);
const evaluationSizes = new Set([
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
  const answer = answers.find(
    (item) => item.question === '01a25258-7a04-72da-8586-44f3ed701c6f'
  )?.value;
  if (answer?.type !== 'text') return false;
  const address = answer.value.trim();
  const match = /^([a-z0-9!#$%&'*+/=?^_{|}~.-]{1,64})@([a-z0-9.-]+)$/i.exec(
    address
  );
  if (!match || address.length > 254) return false;
  const [, localPart, host] = match;
  if (
    localPart.startsWith('.') ||
    localPart.endsWith('.') ||
    localPart.includes('..')
  )
    return false;
  const domain = host.toLowerCase();
  const labels = domain.split('.');
  if (
    labels.length < 2 ||
    !labels.every((label) =>
      /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(label)
    )
  )
    return false;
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
