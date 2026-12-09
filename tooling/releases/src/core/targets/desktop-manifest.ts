import { z } from 'zod';
import { parseManifest } from '../artifacts.ts';
import {
  type DesktopRelease,
  type LocalFiles,
  ManifestValidationError,
} from '../types.ts';
import { desktopIdentity, validDesktopVersion } from '../versions.ts';

export const desktopPointer = 'desktop/stable/latest.json';

const targets = {
  'darwin-aarch64': '-aarch64-darwin.app.tar.gz',
  'darwin-x86_64': '-x86_64-darwin.app.tar.gz',
  'linux-x86_64': '-x86_64-linux.AppImage',
  'windows-x86_64': '-x86_64-windows-setup.exe',
};

const minimumVersion = z.string().regex(/^\d+\.\d+(\.\d+)?$/);
const tauriConfig = z.object({
  bundle: z.object({
    macOS: z.object({ minimumSystemVersion: minimumVersion }),
  }),
});
const packageIdentity = z.object({
  enabled: z.literal(true),
  version: z.string().refine(validDesktopVersion),
  nativeBuild: z.int().positive(),
});
const platformSchema = z.object({
  url: z.url(),
  signature: z.string().trim().min(1),
  minimumSystemVersion: minimumVersion.optional(),
});
const manifestSchema = z.object({
  version: z.string().refine(validDesktopVersion),
  notes: z.string(),
  platforms: z.record(z.string(), platformSchema),
});

export function buildDesktopManifest(
  request: DesktopRelease,
  files: LocalFiles,
  prefix: string
) {
  const { version, nativeBuild, tag } = desktopIdentity(request.tag);
  const config = parseManifest(
    tauriConfig,
    request.tauriConfig,
    'Tauri config'
  );
  const platforms: z.infer<typeof manifestSchema>['platforms'] = {};
  for (const file of files.values()) {
    if (!file.name.endsWith('.release.json')) continue;
    const target = file.name.slice(0, -'.release.json'.length);
    const entry = Object.entries(targets).find(([name]) => name === target);
    if (!entry)
      throw new ManifestValidationError(`Unknown desktop target: ${target}`);

    const metadata = parseManifest(packageIdentity, file.text ?? '', file.name);
    if (metadata.version !== version || metadata.nativeBuild !== nativeBuild) {
      throw new ManifestValidationError(
        `Packaged identity disagrees with release tag for ${target}`
      );
    }
    const name = `Macro-${version}${entry[1]}`;
    if (!files.has(name))
      throw new ManifestValidationError(
        `Missing updater artifact for ${target}`
      );
    const signature = files.get(`${name}.sig`)?.text?.trim();
    if (!signature)
      throw new ManifestValidationError(`Missing signature for ${target}`);
    platforms[target] = {
      url: `${request.baseUrl}/${prefix}${name}`,
      signature,
      ...(target.startsWith('darwin-') && {
        minimumSystemVersion: config.bundle.macOS.minimumSystemVersion,
      }),
    };
  }
  if (!Object.keys(platforms).length)
    throw new ManifestValidationError('No desktop platform to publish');
  return { version, notes: `Macro ${tag}`, platforms };
}

export function channelReferences(
  baseUrl: string,
  manifest: z.infer<typeof manifestSchema>
) {
  return Object.entries(manifest.platforms).map(([target, platform]) => {
    const key = platform.url.slice(baseUrl.length + 1);
    const [, tag] = /^desktop\/releases\/(v[\d.]+)\/[^/]+$/.exec(key) ?? [];
    const suffix = Object.entries(targets).find(
      ([name]) => name === target
    )?.[1];
    if (
      !tag ||
      !suffix ||
      desktopIdentity(tag).version !== manifest.version ||
      platform.url !==
        `${baseUrl}/desktop/releases/${tag}/Macro-${manifest.version}${suffix}`
    ) {
      throw new ManifestValidationError(
        `Invalid current desktop artifact for ${target}: ${platform.url}`
      );
    }
    return { target, key, platform };
  });
}

export function readDesktopManifest(text: string) {
  return parseManifest(manifestSchema, text, desktopPointer);
}
