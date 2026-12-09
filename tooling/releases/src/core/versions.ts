import { gt, valid } from 'semver';
import { match } from 'ts-pattern';
import { ManifestValidationError } from './types.ts';

const calendarTag = /^v(\d{4})\.(\d{1,2})\.(\d{1,2})(?:\.(\d{1,5}))?$/;
const desktopCalendarTag = /^v(\d{4})\.(\d{1,2})\.(\d{1,2})\.(\d{1,4})$/;
const desktopSemVer = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

function calendarVersion(
  match: RegExpExecArray,
  tag: string,
  maxBuild: number
) {
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const build = Number(match[4] ?? 0);
  const date = new Date(0);
  date.setUTCFullYear(year, month - 1, day);
  if (
    year === 0 ||
    build > maxBuild ||
    date.getUTCFullYear() !== year ||
    date.getUTCMonth() !== month - 1 ||
    date.getUTCDate() !== day
  ) {
    throw new ManifestValidationError(`Invalid calendar release tag: ${tag}`);
  }
  return [year, month * 100 + day, build] as const;
}

function desktopParts(tag: string) {
  const calendar = desktopCalendarTag.exec(tag);
  if (calendar) {
    const parts = calendarVersion(calendar, tag, 9999);
    // Match the desktop build script, whose Date.UTC maps years 0–99 to 1900–1999.
    if (parts[0] >= 100) return parts;
  }
  const semver = desktopSemVer.exec(tag);
  if (!semver)
    throw new ManifestValidationError(`Invalid desktop release tag: ${tag}`);
  return [Number(semver[1]), Number(semver[2]), Number(semver[3])] as const;
}

export function desktopIdentity(ref: string) {
  const tag = ref.replace(/^refs\/tags\//, '');
  const parts = desktopParts(tag);
  const [major, minor, patch] = parts;
  const version = parts.join('.');
  const nativeBuild = major * 100_000_000 + minor * 10_000 + patch;
  if (
    !valid(version) ||
    parts.some((part) => part > 9999) ||
    nativeBuild === 0
  ) {
    throw new ManifestValidationError(
      `Invalid desktop release version: ${tag}`
    );
  }
  return { tag, version, nativeBuild };
}

export function calVer(tag: string, target: 'macrod' | 'android'): string {
  const { pattern, maxBuild } = match(target)
    .with('macrod', () => ({ pattern: calendarTag, maxBuild: 65535 }))
    .with('android', () => ({
      pattern: /^v(20\d{2})\.(\d{1,2})\.(\d{1,2})(?:\.(\d{1,2}))?$/,
      maxBuild: 99,
    }))
    .exhaustive();
  const dateParts = pattern.exec(tag);
  if (!dateParts) {
    throw new ManifestValidationError(`Invalid ${target} release tag: ${tag}`);
  }
  return calendarVersion(dateParts, tag, maxBuild).join('.');
}

export function validDesktopVersion(version: string): boolean {
  return /^\d+\.\d+\.\d+$/.test(version) && valid(version) === version;
}

export function isNewer(candidate: string, current: string): boolean {
  return gt(candidate, current);
}
