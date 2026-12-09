import { match } from 'ts-pattern';
import { contentType, isCompanionFile, skipPromotion } from './artifacts.ts';
import {
  androidFiles,
  androidPointer,
  apkName,
  promoteAndroid,
} from './targets/android.ts';
import { cefFiles, cefPrefix, isCefArchive } from './targets/cef.ts';
import { isDesktopArtifact, promoteDesktop } from './targets/desktop.ts';
import { desktopPointer } from './targets/desktop-manifest.ts';
import {
  isMacrodArtifact,
  macrodFiles,
  macrodInstallers,
  macrodPointer,
  promoteMacrod,
} from './targets/macrod.ts';
import {
  ImmutableConflictError,
  type LocalFile,
  type LocalFiles,
  type PublishPlan,
  type ReleaseRequest,
  type RemoteState,
} from './types.ts';
import { calVer, desktopIdentity } from './versions.ts';

export function releaseLayout(request: ReleaseRequest): {
  prefix: string;
  pointer?: string;
  include: (name: string) => boolean;
} {
  return match(request.target)
    .with('desktop', () => ({
      prefix: `desktop/releases/${desktopIdentity(request.tag).tag}/`,
      pointer: desktopPointer,
      include: isDesktopArtifact,
    }))
    .with('macrod', () => {
      calVer(request.tag, 'macrod');
      return {
        prefix: `macrod/releases/${request.tag}/`,
        pointer: macrodPointer,
        include: (name: string) =>
          isMacrodArtifact(request.tag, name) ||
          macrodInstallers.some((installer) => installer === name),
      };
    })
    .with('android', () => {
      calVer(request.tag, 'android');
      const name = apkName(request.tag);
      return {
        prefix: `android/releases/${request.tag}/`,
        pointer: androidPointer,
        include: (file: string) => file === name || file === `${name}.sha256`,
      };
    })
    .with('cef-codecs', () => ({
      prefix: cefPrefix(request.tag),
      include: isCefArchive,
    }))
    .exhaustive();
}

export function immutableFiles(
  request: ReleaseRequest,
  files: LocalFiles
): LocalFile[] {
  return match(request.target)
    .with('desktop', () =>
      [...files.values()].filter(({ name }) => isDesktopArtifact(name))
    )
    .with('macrod', () => macrodFiles(request.tag, files))
    .with('android', () => androidFiles(request.tag, files))
    .with('cef-codecs', () => cefFiles(files))
    .exhaustive();
}

export function planPublish(
  request: ReleaseRequest,
  files: LocalFiles,
  remote: RemoteState
): PublishPlan {
  const { prefix } = releaseLayout(request);
  const binaryFiles = immutableFiles(request, files).sort(
    (a, b) =>
      Number(isCompanionFile(a.name)) - Number(isCompanionFile(b.name)) ||
      a.name.localeCompare(b.name, 'en')
  );
  const available = new Set(remote.keys);
  const skips: PublishPlan['skips'] = [];
  const immutableUploads: PublishPlan['immutableUploads'] = [];

  for (const file of binaryFiles) {
    const key = prefix + file.name;
    if (remote.keys.has(key)) {
      if (remote.hashes.get(key) !== file.sha256)
        throw new ImmutableConflictError(key);
      skips.push(key);
    } else {
      immutableUploads.push({
        key,
        file,
        contentType: contentType(file.name),
        retainUntil: request.retainUntil,
      });
      available.add(key);
    }
  }

  const promotion = match(request)
    .with({ target: 'desktop' }, (desktop) =>
      promoteDesktop(desktop, files, prefix, remote)
    )
    .with({ target: 'macrod' }, (macrod) =>
      promoteMacrod(macrod, files, prefix, remote, available)
    )
    .with({ target: 'android' }, (android) => {
      const [apk] = androidFiles(android.tag, files);
      return promoteAndroid(android, apk, prefix, remote);
    })
    .with({ target: 'cef-codecs' }, () => skipPromotion())
    .exhaustive();
  return { skips, immutableUploads, ...promotion };
}
