import {
  fillMissing,
  type JsonPatchOperation,
  parseArgs,
  themeApi,
} from './theme-api';

// The OAuth authorize page offers "Login with a magic link" whenever the
// application has passwordless login enabled. Macro's email-code sign-in needs
// that setting on (FusionAuth's passwordless API refuses an application without
// it), but the magic-link email carries only a code that page cannot take, so
// the link is hidden in the theme instead, as the register page already does.
const TEMPLATE = 'oauth2Authorize';
const SHOWN = 'passwordlessEnabled=passwordlessEnabled';
const HIDDEN = 'passwordlessEnabled=false';

const { stack, apply } = parseArgs('hide-theme-magic-link.ts');
const api = themeApi(stack);
const [theme, defaultTheme] = await Promise.all([
  api.read(),
  api.readDefault(),
]);
const { messages, missingKeys, missingTemplates } = fillMissing(
  theme,
  defaultTheme
);

const existing = theme.templates?.[TEMPLATE];
const current = existing?.trim() ? existing : undefined;
const source =
  current || missingTemplates.find(([name]) => name === TEMPLATE)?.[1];
if (!source) {
  throw new Error(`Neither this theme nor the default has ${TEMPLATE}`);
}

const calls = source.match(/\[@helpers\.alternativeLogins\b[^\]]*\]/g) ?? [];
if (calls.length !== 1) {
  throw new Error(
    `Expected one alternativeLogins call in ${TEMPLATE}, found ${calls.length}; edit the template by hand`
  );
}
if (source.includes('/oauth2/passwordless')) {
  throw new Error(
    `${TEMPLATE} links to /oauth2/passwordless itself; edit the template by hand`
  );
}
const [call] = calls;
const argument = call.match(
  /\spasswordlessEnabled=(passwordlessEnabled|false)(?=\s+(?:\w+=|\/?\])|\/?\])/
);
if (
  !argument ||
  (call.match(/\bpasswordlessEnabled\s*=/g) ?? []).length !== 1
) {
  throw new Error(
    `alternativeLogins in ${TEMPLATE} passes passwordlessEnabled some other way; edit the template by hand`
  );
}
const updated = source.replace(call, () => call.replace(SHOWN, HIDDEN));

const operations: JsonPatchOperation[] = [];
if (messages !== theme.defaultMessages) {
  // Reject a stale read rather than overwrite another edit.
  operations.push(
    {
      op: 'test',
      path: '/theme/defaultMessages',
      value: theme.defaultMessages,
    },
    { op: 'replace', path: '/theme/defaultMessages', value: messages }
  );
}
if (missingTemplates.length > 0) {
  if (!theme.templates) {
    throw new Error('Theme has no templates object; fill templates by hand');
  }
  operations.push({
    op: 'test',
    path: '/theme/templates',
    value: theme.templates,
  });
}
for (const [name, template] of missingTemplates) {
  operations.push({
    op: 'add',
    path: `/theme/templates/${name}`,
    value: name === TEMPLATE ? updated : template,
  });
}
if (current && updated !== current) {
  operations.push(
    { op: 'test', path: `/theme/templates/${TEMPLATE}`, value: current },
    { op: 'replace', path: `/theme/templates/${TEMPLATE}`, value: updated }
  );
}

console.log(
  updated === source
    ? `${stack}: ${TEMPLATE} already hides the magic link`
    : `${stack}: ${TEMPLATE}: ${SHOWN} -> ${HIDDEN}`
);
if (missingKeys.length > 0) {
  console.log(
    `${stack}: adding ${missingKeys.length} keys the theme lacks, with FusionAuth's default text: ${missingKeys.join(', ')}`
  );
}
if (missingTemplates.length > 0) {
  console.log(
    `${stack}: adding ${missingTemplates.length} page templates the theme lacks, from FusionAuth's default theme: ${missingTemplates.map(([name]) => name).join(', ')}`
  );
}
if (operations.length === 0) {
  console.log('Already up to date.');
} else if (!apply) {
  console.log(
    'Preview only. Use --apply after authorization to update the theme.'
  );
} else {
  await api.patch(operations);
  console.log('Theme updated.');
}
