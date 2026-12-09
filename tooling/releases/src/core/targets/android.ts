import { z } from 'zod';
import {
  manifestPointer,
  parseManifest,
  skipPromotion,
  verifiedPair,
} from '../artifacts.ts';
import {
  type AndroidRelease,
  type LocalFile,
  type LocalFiles,
  ManifestValidationError,
  type Promotion,
  type RemoteState,
} from '../types.ts';
import { calVer, isNewer } from '../versions.ts';

export const androidPointer = 'android/latest.json';
export const apkName = (tag: string) => `macro-${tag}-android-arm64.apk`;

const manifestSchema = z.object({
  tag_name: z.string(),
  assets: z
    .array(
      z.object({
        name: z.string(),
        browser_download_url: z.url(),
        sha256: z.string().regex(/^[a-f\d]{64}$/i),
      })
    )
    .optional(),
});

export function androidFiles(tag: string, files: LocalFiles) {
  const name = apkName(tag);
  const apk = files.get(name);
  if (!apk) throw new ManifestValidationError(`Missing ${name}`);
  return verifiedPair(files, apk);
}

export function promoteAndroid(
  request: AndroidRelease,
  apk: LocalFile,
  prefix: string,
  remote: RemoteState
): Promotion {
  if (remote.pointerText !== undefined) {
    const current = parseManifest(
      manifestSchema,
      remote.pointerText,
      androidPointer
    );
    if (
      isNewer(
        calVer(current.tag_name, 'android'),
        calVer(request.tag, 'android')
      )
    ) {
      return skipPromotion(
        `${request.tag} is older than ${current.tag_name}. Skipping Android promotion.`
      );
    }
  }
  const asset = {
    name: apk.name,
    browser_download_url: `${request.baseUrl}/${prefix}${apk.name}`,
    sha256: apk.sha256,
  };
  return {
    copies: [],
    pointerUploads: [
      manifestPointer(androidPointer, {
        tag_name: request.tag,
        assets: [asset],
      }),
    ],
    invalidationPaths: [`/${androidPointer}`],
  };
}
