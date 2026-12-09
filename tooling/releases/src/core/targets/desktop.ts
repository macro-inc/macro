import { contentType, manifestPointer, skipPromotion } from '../artifacts.ts';
import {
  type DesktopRelease,
  type LocalFiles,
  ManifestValidationError,
  type Promotion,
  type RemoteState,
} from '../types.ts';
import { desktopIdentity, isNewer } from '../versions.ts';
import {
  buildDesktopManifest,
  channelReferences,
  desktopPointer,
  readDesktopManifest,
} from './desktop-manifest.ts';

export const isDesktopArtifact = (name: string) =>
  /(?:\.dmg|\.app\.tar\.gz(?:\.sig)?|\.AppImage(?:\.sig)?|-setup\.exe(?:\.sig)?|SHA256SUMS|\.release\.json)$/.test(
    name
  );

const aliases = {
  '-aarch64-darwin.dmg': 'Macro-macos-arm64.dmg',
  '-x86_64-darwin.dmg': 'Macro-macos-x86_64.dmg',
  '-x86_64-linux.AppImage': 'Macro-linux-x86_64.AppImage',
  '-x86_64-windows-setup.exe': 'Macro-windows-x86_64-setup.exe',
};

export function desktopReferenceKeys(
  request: DesktopRelease,
  current: string
): string[] {
  const manifest = readDesktopManifest(current);
  if (manifest.version !== desktopIdentity(request.tag).version) return [];
  return channelReferences(request.baseUrl, manifest).map(({ key }) => key);
}

export function promoteDesktop(
  request: DesktopRelease,
  files: LocalFiles,
  prefix: string,
  remote: RemoteState
): Promotion {
  const manifest = buildDesktopManifest(request, files, prefix);
  if (remote.pointerText !== undefined) {
    const current = readDesktopManifest(remote.pointerText);
    if (isNewer(current.version, manifest.version)) {
      return skipPromotion(
        `Desktop ${manifest.version} is older than ${current.version}. Skipping stable promotion.`
      );
    }
    if (current.version === manifest.version) {
      for (const { target, key, platform } of channelReferences(
        request.baseUrl,
        current
      )) {
        const candidate = manifest.platforms[target];
        if (
          candidate &&
          (candidate.url !== platform.url ||
            candidate.signature !== platform.signature ||
            candidate.minimumSystemVersion !== platform.minimumSystemVersion)
        ) {
          throw new ManifestValidationError(
            `Desktop ${manifest.version} already has different metadata for ${target}`
          );
        }
        if (!candidate && !remote.keys.has(key)) {
          throw new ManifestValidationError(
            `Current desktop updater artifact is missing for ${target}: ${key}`
          );
        }
        manifest.platforms[target] = candidate ?? platform;
      }
    }
  }

  const copies = Object.entries(aliases).flatMap(([suffix, alias]) => {
    const filename = `Macro-${manifest.version}${suffix}`;
    if (!files.has(filename)) return [];
    return [
      {
        source: `${prefix}${filename}`,
        key: `desktop/stable/${alias}`,
        contentType: contentType(filename),
        filename,
      },
    ];
  });
  return {
    copies,
    pointerUploads: [manifestPointer(desktopPointer, manifest)],
    invalidationPaths: ['/desktop/stable/*'],
  };
}
