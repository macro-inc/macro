import { describe, expect, it } from 'vitest';
import { DEFAULT_PROJECT_SETTINGS } from './project';
import {
  captureProjectSavedView,
  readProjectSavedView,
} from './project-saved-view';

const TEAM_TAGS = '0190f5c2-7a1e-7c3b-9e2d-4b5a6c7d8e01';
const ENG = '0190f5c2-7a1e-7c3b-9e2d-4b5a6c7d8e02';

describe('project saved views', () => {
  it('saves a tag filter and tag grouping', () => {
    const settings = {
      ...DEFAULT_PROJECT_SETTINGS,
      tags: [{ propertyDefinitionId: TEAM_TAGS, optionId: ENG }],
      groupBy: 'tag' as const,
    };
    const captured = captureProjectSavedView(settings, 'all');
    expect(captured._unsafeUnwrap().settings).toEqual(settings);
    expect(readProjectSavedView(captured._unsafeUnwrap())).toEqual({
      config: captured._unsafeUnwrap(),
      issues: [],
    });
  });

  it('rejects a tag filter without its tag set', () => {
    const { issues } = readProjectSavedView({
      kind: 'projects',
      version: 1,
      scope: 'all',
      settings: { ...DEFAULT_PROJECT_SETTINGS, tags: ['eng'] },
    });
    expect(issues).not.toEqual([]);
  });

  it('rejects tag ids Soup would refuse when the view runs', () => {
    for (const tag of [
      { propertyDefinitionId: '', optionId: ENG },
      { propertyDefinitionId: TEAM_TAGS, optionId: 'eng' },
    ]) {
      const { issues } = readProjectSavedView({
        kind: 'projects',
        version: 1,
        scope: 'all',
        settings: { ...DEFAULT_PROJECT_SETTINGS, tags: [tag] },
      });
      expect(issues).not.toEqual([]);
    }
  });

  it('rejects tag filters across more tag sets than Soup checks per project', () => {
    const tags = ['1', '2', '3'].map((n) => ({
      propertyDefinitionId: `0190f5c2-7a1e-7c3b-9e2d-4b5a6c7d8e1${n}`,
      optionId: ENG,
    }));
    const read = (count: number) =>
      readProjectSavedView({
        kind: 'projects',
        version: 1,
        scope: 'all',
        settings: { ...DEFAULT_PROJECT_SETTINGS, tags: tags.slice(0, count) },
      }).issues;
    expect(read(2)).toEqual([]);
    expect(read(3)).not.toEqual([]);
  });

  it('rejects more tag filters than Soup checks per project', () => {
    const tags = Array.from({ length: 11 }, (_, n) => ({
      propertyDefinitionId: '0190f5c2-7a1e-7c3b-9e2d-4b5a6c7d8e11',
      optionId: `0190f5c2-7a1e-7c3b-9e2d-4b5a6c7d8f${String(n).padStart(2, '0')}`,
    }));
    const read = (count: number) =>
      readProjectSavedView({
        kind: 'projects',
        version: 1,
        scope: 'all',
        settings: { ...DEFAULT_PROJECT_SETTINGS, tags: tags.slice(0, count) },
      }).issues;
    expect(read(10)).toEqual([]);
    expect(read(11)).not.toEqual([]);
  });

  it('reads views saved before tags without a tag filter', () => {
    const { tags: _tags, ...settings } = DEFAULT_PROJECT_SETTINGS;
    const { config, issues } = readProjectSavedView({
      kind: 'projects',
      version: 1,
      scope: 'all',
      settings,
    });
    expect(issues).toEqual([]);
    expect(config.settings.tags).toEqual([]);
  });
});
