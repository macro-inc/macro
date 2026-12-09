import { parseArgs } from 'node:util';
import { match, P } from 'ts-pattern';
import { z } from 'zod';
import { executePublish } from './core/execute.ts';
import { releaseLayout } from './core/plan.ts';
import { CloudFrontCdn, S3Storage } from './outbound/aws.ts';
import { readLocalFiles, readText } from './outbound/fs.ts';

const argumentOptions = {
  tag: { type: 'string' },
  'artifacts-dir': { type: 'string' },
  bucket: { type: 'string' },
  'base-url': { type: 'string' },
  'distribution-id': { type: 'string' },
  'tauri-config': { type: 'string' },
  'retention-days': { type: 'string' },
  'dry-run': { type: 'boolean' },
} as const;

const required = z.string().min(1);
const common = {
  tag: required,
  'artifacts-dir': required,
  bucket: required,
  'retention-days': z
    .string()
    .regex(/^\d+$/)
    .default('365')
    .transform(Number)
    .pipe(z.int()),
  'dry-run': z.boolean().default(false),
};
const publishing = {
  ...common,
  'base-url': z
    .url({ protocol: /^https$/ })
    .transform((url) => new URL(url))
    .refine(
      (url) => !url.username && !url.password && !url.search && !url.hash,
      'Use an HTTPS base URL without credentials, query or fragment'
    )
    .transform((url) => url.href.replace(/\/+$/, '')),
  'distribution-id': required,
};
const cliOptions = z.discriminatedUnion('target', [
  z.strictObject({
    ...publishing,
    target: z.literal('desktop'),
    'tauri-config': required,
  }),
  z.strictObject({ ...publishing, target: z.literal('macrod') }),
  z.strictObject({ ...publishing, target: z.literal('android') }),
  z.strictObject({ ...common, target: z.literal('cef-codecs') }),
]);

async function main([target, ...args]: string[]) {
  const { values, tokens } = parseArgs({
    args,
    options: argumentOptions,
    tokens: true,
  });
  const seen = new Set<string>();
  for (const token of tokens) {
    if (token.kind !== 'option') continue;
    if (seen.has(token.name))
      throw new Error(`Repeated option --${token.name}`);
    seen.add(token.name);
  }
  const options = cliOptions.parse({ ...values, target });
  const days = options['retention-days'];
  const retainUntil =
    days > 0 ? new Date(Date.now() + days * 86_400_000) : undefined;
  if (retainUntil && !Number.isFinite(retainUntil.getTime())) {
    throw new Error('Retention days exceed the supported date range');
  }

  const release = { tag: options.tag, retainUntil };
  const { request, distributionId } = await match(options)
    .with({ target: 'desktop' }, async (desktop) => ({
      request: {
        ...release,
        target: desktop.target,
        baseUrl: desktop['base-url'],
        tauriConfig: await readText(desktop['tauri-config']),
      },
      distributionId: desktop['distribution-id'],
    }))
    .with({ target: P.union('macrod', 'android') }, (publishing) => ({
      request: {
        ...release,
        target: publishing.target,
        baseUrl: publishing['base-url'],
      },
      distributionId: publishing['distribution-id'],
    }))
    .with({ target: 'cef-codecs' }, ({ target }) => ({
      request: { ...release, target },
      distributionId: undefined,
    }))
    .exhaustive();

  const files = await readLocalFiles(
    options['artifacts-dir'],
    releaseLayout(request).include
  );
  const cdn =
    distributionId === undefined
      ? undefined
      : new CloudFrontCdn(distributionId);
  await executePublish(request, files, {
    storage: new S3Storage(options.bucket),
    cdn,
    dryRun: options['dry-run'],
    log: console.log,
  });
}

if (import.meta.main) {
  try {
    await main(process.argv.slice(2));
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
