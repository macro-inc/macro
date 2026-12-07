import { readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { ELEMENT_SPECS, SKIPPED_COMPONENTS } from './catalog';

// Vitest runs from apps/web; jsdom gives modules no file URL.
const COMPONENTS = resolve(process.cwd(), 'src/components/ui/components');

/** Every shared component: a `Name.tsx` file or a `Name/` folder. */
function sharedComponents(): string[] {
  return readdirSync(COMPONENTS, { withFileTypes: true }).flatMap((entry) => {
    if (entry.isDirectory())
      return /^[A-Z]/.test(entry.name) ? [entry.name] : [];
    const match = entry.name.match(/^([A-Z]\w*)\.tsx$/);
    return match?.[1] ? [match[1]] : [];
  });
}

/** `Dropdown.Sub` and `Dropdown` both account for `Dropdown`. */
const base = (component: string) => component.split('.')[0];

describe('the element catalog', () => {
  it('exports or skips, with a reason, every shared component', () => {
    const accounted = new Set([
      ...ELEMENT_SPECS.map((spec) => base(spec.component)),
      ...SKIPPED_COMPONENTS.map((skipped) => base(skipped.component)),
    ]);
    expect(
      sharedComponents().filter((component) => !accounted.has(component))
    ).toEqual([]);
    for (const skipped of SKIPPED_COMPONENTS)
      expect(skipped.reason.length, skipped.component).toBeGreaterThan(10);
  });

  it('gives every element a unique macro- tag', () => {
    const tags = ELEMENT_SPECS.map((spec) => spec.tag);
    expect(new Set(tags).size).toBe(tags.length);
  });

  it('never exports and skips the same component', () => {
    const exported = new Set(ELEMENT_SPECS.map((spec) => spec.component));
    expect(
      SKIPPED_COMPONENTS.filter((skipped) => exported.has(skipped.component))
    ).toEqual([]);
  });
});
