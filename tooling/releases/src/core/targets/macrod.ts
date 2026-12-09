import { z } from 'zod';
import {
  contentType,
  manifestPointer,
  parseManifest,
  skipPromotion,
  verifiedPair,
} from '../artifacts.ts';
import {
  type LocalFiles,
  type MacrodRelease,
  ManifestValidationError,
  type Promotion,
  type RemoteState,
} from '../types.ts';
import { calVer, isNewer } from '../versions.ts';

export const macrodPointer = 'macrod/latest.json';
export const macrodInstallers = [
  'macrod-install.sh',
  'macrod-install.ps1',
] as const;

const manifestSchema = z.object({
  tag_name: z.string(),
  assets: z
    .array(z.object({ name: z.string(), browser_download_url: z.url() }))
    .optional(),
});

function isArchive(tag: string, name: string): boolean {
  const prefix = `macrod-${tag}-`;
  return (
    name.startsWith(prefix) &&
    /^(?:(?:linux|macos)-\w+\.tar\.gz|windows-\w+\.zip)$/.test(
      name.slice(prefix.length)
    )
  );
}

export function isMacrodArtifact(tag: string, name: string): boolean {
  return isArchive(tag, name.replace(/\.sha256$/, ''));
}

export function macrodFiles(tag: string, files: LocalFiles) {
  const archives = [...files.values()].filter(({ name }) =>
    isArchive(tag, name)
  );
  if (!archives.length)
    throw new ManifestValidationError(
      `No versioned archives to publish for ${tag}`
    );
  return archives.flatMap((archive) => verifiedPair(files, archive));
}

export function promoteMacrod(
  request: MacrodRelease,
  files: LocalFiles,
  prefix: string,
  remote: RemoteState,
  availableKeys: ReadonlySet<string>
): Promotion {
  if (remote.pointerText !== undefined) {
    const current = parseManifest(
      manifestSchema,
      remote.pointerText,
      macrodPointer
    );
    if (
      isNewer(calVer(current.tag_name, 'macrod'), calVer(request.tag, 'macrod'))
    ) {
      return skipPromotion(
        `${request.tag} is older than ${current.tag_name}. Skipping macrod promotion.`
      );
    }
  }

  // Only advertise complete pairs, including platforms from partial publishes.
  const names = [...availableKeys]
    .filter((key) => key.startsWith(prefix))
    .map((key) => key.slice(prefix.length))
    .filter(
      (name) =>
        isArchive(request.tag, name) &&
        availableKeys.has(`${prefix}${name}.sha256`)
    )
    .sort();
  const assets = names
    .flatMap((name) => [name, `${name}.sha256`])
    .map((name) => ({
      name,
      browser_download_url: `${request.baseUrl}/${prefix}${name}`,
    }));

  const installers = macrodInstallers.flatMap((name) => {
    const file = files.get(name);
    if (!file) return [];
    return [
      {
        key: `macrod/${name.slice('macrod-'.length)}`,
        contentType: contentType(name),
        body: { file },
      },
    ];
  });
  return {
    copies: [],
    pointerUploads: [
      ...installers,
      manifestPointer(macrodPointer, { tag_name: request.tag, assets }),
    ],
    invalidationPaths: [
      '/macrod/latest.json',
      '/macrod/install.sh',
      '/macrod/install.ps1',
    ],
  };
}
