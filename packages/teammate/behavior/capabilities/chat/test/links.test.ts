import { expect, test } from 'bun:test';
import { mentionLinks, mentionOf } from '../links.ts';

const app = 'https://dev.macro.com';
const doc = '01a23dc9-d468-7e56-8a61-8ac9cb486684';
const task = '01a23dc4-dd9e-7103-9738-fd8d597f02bd';
const chip = (id: string, blockName: string, blockParams = {}) =>
  `<m-document-mention>${JSON.stringify({ documentId: id, documentName: '', blockName, blockParams })}</m-document-mention>`;

test('a link to a document or a task on its own app becomes that item’s chip, bare or as a Markdown link', () => {
  expect(
    mentionLinks(
      `Here is the drawing: ${app}/app/md/${doc}. And [the task](${app}/app/task/${task}), done.`,
      app
    )
  ).toBe(
    `Here is the drawing: ${chip(doc, 'md')}. And ${chip(task, 'task')}, done.`
  );
});

test('channels, projects and the SDK’s mail form get their own block names; a message link keeps its message', () => {
  expect(
    mentionOf(`${app}/app/channel/${doc}?channel_message_id=${task}`, app)
  ).toBe(chip(doc, 'channel', { channel_message_id: task }));
  expect(mentionOf(`${app}/app/initiative/${doc}`, app)).toBe(
    chip(doc, 'initiative')
  );
  expect(mentionOf(`${app}/app/mail/${doc}`, app)).toBe(chip(doc, 'email'));
});

test('other sites, another environment’s app, and Macro pages that are no one item stay links', () => {
  const text = [
    `https://macro.com/app/md/${doc}`,
    `[my screen](${app}/app/screen/${doc}?mode=drive)`,
    'https://commons.wikimedia.org/wiki/File:Frog.jpg',
    `${app}/app/md/not-an-id`,
  ].join('\n');
  expect(mentionLinks(text, app)).toBe(text);
});

test('code and existing tags are left as they are, even when they hold a Macro link', () => {
  const text = [
    `\`${app}/app/md/${doc}\``,
    '```',
    `${app}/app/task/${task}`,
    '```',
    `<m-link>{"url":"${app}/app/md/${doc}","text":"doc","title":""}</m-link>`,
    chip(doc, 'md'),
  ].join('\n');
  expect(mentionLinks(text, app)).toBe(text);
});

test('a titled Markdown link, an autolink and a bold link become chips; an image and an HTML link stay as they are', () => {
  expect(mentionLinks(`[x](${app}/app/md/${doc} "Notes")`, app)).toBe(
    chip(doc, 'md')
  );
  expect(mentionLinks(`see <${app}/app/md/${doc}>`, app)).toBe(
    `see ${chip(doc, 'md')}`
  );
  expect(mentionLinks(`**${app}/app/task/${task}**`, app)).toBe(
    `**${chip(task, 'task')}**`
  );
  const kept = [
    `![drawing](${app}/app/image/${doc})`,
    `<a href="${app}/app/md/${doc}">doc</a>`,
    '~~~',
    `${app}/app/md/${doc}`,
    '~~~',
  ].join('\n');
  expect(mentionLinks(kept, app)).toBe(kept);
});
