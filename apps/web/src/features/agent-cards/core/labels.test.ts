import { describe, expect, it } from 'vitest';
import { itemKind } from './labels';

describe('itemKind', () => {
  it('names a task by its subtype, not as a document', () => {
    expect(itemKind('document', { fileType: 'md', subType: 'task' })).toBe(
      'Task'
    );
  });

  it('names snippets and skills by their subtype', () => {
    expect(itemKind('document', { fileType: 'md', subType: 'snippet' })).toBe(
      'Snippet'
    );
    expect(itemKind('document', { fileType: 'md', subType: 'skill' })).toBe(
      'Skill'
    );
  });

  it('names a document without a subtype by its file type', () => {
    expect(itemKind('document', { fileType: 'pdf' })).toBe('PDF');
    expect(itemKind('document', { fileType: 'canvas' })).toBe('Canvas');
    expect(itemKind('document', { fileType: 'pptx' })).toBe('Presentation');
    expect(itemKind('document', { fileType: 'md' })).toBe('Document');
  });

  it('names other items by their own type', () => {
    expect(itemKind('channel')).toBe('Channel');
    expect(itemKind('channel', { channelType: 'directMessage' })).toBe(
      'Direct message'
    );
    expect(itemKind('email_thread')).toBe('Email');
    expect(itemKind('project')).toBe('Folder');
    expect(itemKind('initiative')).toBe('Project');
    expect(itemKind('routine')).toBe('Routine');
    expect(itemKind('database')).toBe('Database');
  });
});
