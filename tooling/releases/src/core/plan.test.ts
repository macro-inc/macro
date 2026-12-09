import { expect, test } from 'bun:test';
import { planPublish } from './plan.ts';
import {
  ChecksumMismatchError,
  type DesktopRelease,
  ImmutableConflictError,
  type LocalFile,
  ManifestValidationError,
  type PublishPlan,
  type RemoteState,
} from './types.ts';

const tag = 'v2026.1.2.3';
const baseUrl = 'https://releases.macro.com';
const sha256 = 'a'.repeat(64);
const retainUntil = new Date('2027-01-01T00:00:00Z');
const emptyRemote: RemoteState = { keys: new Set(), hashes: new Map() };

function local(name: string, text?: string): LocalFile {
  return {
    name,
    path: `/input/${name}`,
    size: text?.length ?? 100,
    sha256,
    text,
  };
}

function files(...entries: LocalFile[]) {
  return new Map(entries.map((file) => [file.name, file]));
}

function manifest(plan: PublishPlan) {
  const body = plan.pointerUploads.at(-1)?.body;
  if (!body || !('text' in body)) throw new Error('No manifest produced');
  return JSON.parse(body.text);
}

const desktop: DesktopRelease = {
  target: 'desktop',
  tag,
  baseUrl,
  retainUntil,
  tauriConfig: '{"bundle":{"macOS":{"minimumSystemVersion":"14.0"}}}',
};
const version = '2026.102.3';
const desktopPrefix = `desktop/releases/${tag}/`;
const linux = `Macro-${version}-x86_64-linux.AppImage`;
const mac = `Macro-${version}-aarch64-darwin.app.tar.gz`;

function signed(
  target: string,
  name: string,
  signature = 'test-signature'
): LocalFile[] {
  return [
    local(
      `${target}.release.json`,
      '{"enabled":true,"version":"2026.102.3","nativeBuild":202601020003}'
    ),
    local(name),
    local(`${name}.sig`, signature),
  ];
}

test('desktop plans signed updater URLs and copies with versioned filenames', () => {
  const dmg = `Macro-${version}-aarch64-darwin.dmg`;
  const artifacts = files(
    ...signed('linux-x86_64', linux),
    ...signed('darwin-aarch64', mac),
    local(dmg),
    local('latest.json')
  );
  const plan = planPublish(desktop, artifacts, emptyRemote);

  expect(manifest(plan)).toEqual({
    version,
    notes: `Macro ${tag}`,
    platforms: {
      'linux-x86_64': {
        url: `${baseUrl}/${desktopPrefix}${linux}`,
        signature: 'test-signature',
      },
      'darwin-aarch64': {
        url: `${baseUrl}/${desktopPrefix}${mac}`,
        signature: 'test-signature',
        minimumSystemVersion: '14.0',
      },
    },
  });
  expect(plan.immutableUploads.map(({ file }) => file.name).sort()).toEqual(
    [
      'darwin-aarch64.release.json',
      'linux-x86_64.release.json',
      dmg,
      linux,
      `${linux}.sig`,
      mac,
      `${mac}.sig`,
    ].sort()
  );
  expect(
    plan.immutableUploads
      .slice(0, 3)
      .map(({ file }) => file.name)
      .sort()
  ).toEqual([dmg, linux, mac].sort());
  expect(
    plan.immutableUploads.every((op) => op.retainUntil === retainUntil)
  ).toBe(true);
  expect(plan.copies).toContainEqual({
    source: desktopPrefix + dmg,
    key: 'desktop/stable/Macro-macos-arm64.dmg',
    contentType: 'application/x-apple-diskimage',
    filename: dmg,
  });
  expect(plan.invalidationPaths).toEqual(['/desktop/stable/*']);
});

test('desktop rejects mismatched identities and missing or blank signatures', () => {
  const artifacts = files(...signed('linux-x86_64', linux));
  artifacts.set(
    'linux-x86_64.release.json',
    local(
      'linux-x86_64.release.json',
      '{"enabled":true,"version":"2026.102.3","nativeBuild":123}'
    )
  );
  expect(() => planPublish(desktop, artifacts, emptyRemote)).toThrow(
    /Packaged identity/
  );
  const unsigned = files(...signed('linux-x86_64', linux));
  unsigned.delete(`${linux}.sig`);
  expect(() => planPublish(desktop, unsigned, emptyRemote)).toThrow(
    /Missing signature/
  );
  expect(() =>
    planPublish(
      desktop,
      files(...signed('linux-x86_64', linux, '\n')),
      emptyRemote
    )
  ).toThrow(ManifestValidationError);
});

test('desktop merges same-version platforms only when previous artifact URLs still exist', () => {
  const firstPlan = planPublish(
    desktop,
    files(...signed('linux-x86_64', linux)),
    emptyRemote
  );
  const pointerText = JSON.stringify(manifest(firstPlan));
  const artifacts = files(...signed('darwin-aarch64', mac));
  const state = { ...emptyRemote, pointerText };

  expect(() => planPublish(desktop, artifacts, state)).toThrow(
    /Current desktop updater artifact is missing/
  );

  const merged = planPublish(desktop, artifacts, {
    ...state,
    keys: new Set([desktopPrefix + linux]),
  });
  expect(Object.keys(manifest(merged).platforms).sort()).toEqual([
    'darwin-aarch64',
    'linux-x86_64',
  ]);
  expect(() =>
    planPublish(
      desktop,
      files(...signed('linux-x86_64', linux, 'changed')),
      state
    )
  ).toThrow(/already has different metadata/);
});

test('an older desktop version plans artifacts but leaves stable untouched', () => {
  const plan = planPublish(desktop, files(...signed('linux-x86_64', linux)), {
    ...emptyRemote,
    pointerText: '{"version":"2026.102.10","notes":"","platforms":{}}',
  });
  expect(plan.immutableUploads).toHaveLength(3);
  expect(plan.copies).toEqual([]);
  expect(plan.pointerUploads).toEqual([]);
  expect(plan.invalidationPaths).toEqual([]);
  expect(plan.note).toContain('Skipping stable promotion');
});

test('macrod merges complete remote platform pairs and installs scripts before the feed', () => {
  const request = { target: 'macrod', tag, baseUrl, retainUntil } as const;
  const prefix = `macrod/releases/${tag}/`;
  const archive = `macrod-${tag}-linux-x86_64.tar.gz`;
  const olderUpload = `macrod-${tag}-windows-x86_64.zip`;
  const artifacts = files(
    local(archive),
    local(`${archive}.sha256`, `${sha256}  ${archive}\n`),
    local('macrod-linux-x86_64.tar.gz'),
    local('macrod-install.sh'),
    local('macrod-install.ps1')
  );
  const plan = planPublish(request, artifacts, {
    ...emptyRemote,
    keys: new Set([
      prefix + olderUpload,
      `${prefix}${olderUpload}.sha256`,
      `${prefix}macrod-${tag}-macos-aarch64.tar.gz`,
    ]),
  });

  expect(plan.immutableUploads.map(({ file }) => file.name)).toEqual([
    archive,
    `${archive}.sha256`,
  ]);
  expect(plan.pointerUploads.map(({ key }) => key)).toEqual([
    'macrod/install.sh',
    'macrod/install.ps1',
    'macrod/latest.json',
  ]);
  expect(manifest(plan)).toEqual({
    tag_name: tag,
    assets: [
      archive,
      `${archive}.sha256`,
      olderUpload,
      `${olderUpload}.sha256`,
    ].map((name) => ({
      name,
      browser_download_url: `${baseUrl}/${prefix}${name}`,
    })),
  });
  expect(plan.invalidationPaths).toEqual([
    '/macrod/latest.json',
    '/macrod/install.sh',
    '/macrod/install.ps1',
  ]);

  const older = planPublish(request, artifacts, {
    ...emptyRemote,
    pointerText: '{"tag_name":"v2026.01.02.10","assets":[]}',
  });
  expect(older.pointerUploads).toEqual([]);
  expect(older.invalidationPaths).toEqual([]);

  artifacts.set(
    `${archive}.sha256`,
    local(`${archive}.sha256`, `${sha256}  different.zip\n`)
  );
  expect(() => planPublish(request, artifacts, emptyRemote)).toThrow(
    ChecksumMismatchError
  );
});

test('Android verifies the APK checksum and promotes one versioned asset', () => {
  const request = { target: 'android', tag, baseUrl, retainUntil } as const;
  const apk = `macro-${tag}-android-arm64.apk`;
  const artifacts = files(local(apk), local(`${apk}.sha256`, 'different'));
  expect(() => planPublish(request, artifacts, emptyRemote)).toThrow(
    ChecksumMismatchError
  );
  artifacts.set(`${apk}.sha256`, local(`${apk}.sha256`, `${sha256}\n`));

  const plan = planPublish(request, artifacts, emptyRemote);
  expect(plan.immutableUploads.map(({ file }) => file.name)).toEqual([
    apk,
    `${apk}.sha256`,
  ]);
  expect(manifest(plan)).toEqual({
    tag_name: tag,
    assets: [
      {
        name: apk,
        browser_download_url: `${baseUrl}/android/releases/${tag}/${apk}`,
        sha256,
      },
    ],
  });
  expect(plan.invalidationPaths).toEqual(['/android/latest.json']);
  const older = planPublish(request, artifacts, {
    ...emptyRemote,
    pointerText: '{"tag_name":"v2026.1.3","assets":[]}',
  });
  expect(older.pointerUploads).toEqual([]);
  expect(older.invalidationPaths).toEqual([]);
});

test('CEF plans immutable objects only, skips same bytes and refuses conflicting bytes', () => {
  const request = {
    target: 'cef-codecs',
    tag: 'cef-151.0.1',
    retainUntil,
  } as const;
  const archive = 'cef_binary_example.tar.bz2';
  const artifacts = files(local(archive), local('notes.txt'));
  const key = 'cef-codecs/cef-151.0.1/cef_binary_example.tar.bz2';
  const plan = planPublish(request, artifacts, {
    ...emptyRemote,
    keys: new Set([`${key}.extra`]),
  });
  expect(plan.immutableUploads).toMatchObject([{ key, retainUntil }]);
  expect(plan.copies).toEqual([]);
  expect(plan.pointerUploads).toEqual([]);
  expect(plan.invalidationPaths).toEqual([]);

  const state = { keys: new Set([key]), hashes: new Map([[key, sha256]]) };
  const existing = planPublish(request, artifacts, state);
  expect(existing.skips).toEqual([key]);
  expect(existing.immutableUploads).toEqual([]);
  state.hashes.set(key, 'different');
  expect(() => planPublish(request, artifacts, state)).toThrow(
    ImmutableConflictError
  );
});
