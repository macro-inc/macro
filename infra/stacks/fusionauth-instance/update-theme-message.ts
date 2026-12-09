import {
  fillMissing,
  type JsonPatchOperation,
  parseArgs,
  themeApi,
  withEnd,
} from './theme-api';

const entry =
  "[IdentityProviderValidationException]=We couldn't complete sign-in. Return to Macro and try again, or choose Continue with email. If this address is connected as an additional inbox on another Macro account, sign in with the email you originally used to create your account. If this keeps happening, contact support.";

const { stack, apply } = parseArgs('update-theme-message.ts');
const api = themeApi(stack);
const [theme, defaultTheme] = await Promise.all([
  api.read(),
  api.readDefault(),
]);
const messages = theme.defaultMessages;
const {
  messages: filled,
  missingKeys,
  missingTemplates,
} = fillMissing(theme, defaultTheme);

const existingEntry = /^\[IdentityProviderValidationException\]=[^\r\n]*/m;
const updated = existingEntry.test(filled)
  ? filled.replace(existingEntry, entry)
  : `${withEnd(filled)}${entry}\n`;

console.log(`${stack}: ${entry}`);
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
if (updated === messages && missingTemplates.length === 0) {
  console.log('Already up to date.');
} else if (!apply) {
  console.log(
    'Preview only. Use --apply after authorization to update the theme.'
  );
} else {
  if (missingTemplates.length > 0 && !theme.templates) {
    throw new Error('Theme has no templates object; fill templates by hand');
  }
  const operations: JsonPatchOperation[] = [
    // Reject a stale read rather than overwrite another message edit.
    { op: 'test', path: '/theme/defaultMessages', value: messages },
    { op: 'replace', path: '/theme/defaultMessages', value: updated },
    ...(missingTemplates.length > 0 && theme.templates
      ? [
          {
            op: 'test' as const,
            path: '/theme/templates',
            value: theme.templates,
          },
        ]
      : []),
    ...missingTemplates.map(
      ([name, template]): JsonPatchOperation => ({
        op: 'add',
        path: `/theme/templates/${name}`,
        value: template,
      })
    ),
  ];
  await api.patch(operations);
  console.log('Theme message updated.');
}
