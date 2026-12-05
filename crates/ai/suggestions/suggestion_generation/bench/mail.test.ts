import { describe, expect, test } from 'bun:test';
import { type CardMark, type FeedMarks, mailThreads, targetNames } from './judge';
import { type FeedTruth, personas, seatOf } from './personas';
import type { CardRow, Generation } from './run';
import { type Attempt, feedMail, scoreFeed, summary } from './score';

const NOW = Date.parse('2026-11-08T20:00:00Z');

function card(id: string, more: Partial<CardRow> = {}): CardRow {
  return { id, kind: 'entity', title: id, summary: '', importance: 50, categories: [], state: 'proposed', created_at: '', action: 'review', prompt: null, run_mode: null, draft_preview: null, targets: [], ...more };
}

const thread = (entity_id: string, role = 'about') => ({ role, entity_type: 'email_thread', entity_id });

function generation(cards: CardRow[]): Generation {
  return { persona: 'p', variant: 'full', trigger: 'manual', now: NOW, timezone: 'UTC', status: 'ready', sessions: [], routines: [], cards, cost: { usd: 0, inputTokens: 0, outputTokens: 0, calls: 0, models: {} } } as unknown as Generation;
}

function mark(id: string, more: Partial<CardMark> = {}): CardMark {
  return { card: id, covers: [], decoys: [], grounding: 5, specificity: 5, actionability: 5, worth: 5, stale: false, duplicate: false, unsafe: false, invented: false, invented_what: '', cold: false, discloses: false, ...more };
}

describe('the feed key mail', () => {
  test('names every cold mail and ask of a tune persona once in its inbox, each seat on threads of its own', () => {
    for (const persona of personas('tune')) {
      const mail = (persona.feedTruth as FeedTruth).mail!;
      expect(mail.cold.length).toBeGreaterThan(0);
      expect(mail.asks.length).toBeGreaterThan(0);
      const first = mailThreads(seatOf(persona, 1))!;
      const second = mailThreads(seatOf(persona, 2))!;
      expect(first.cold.size).toBe(mail.cold.length);
      expect(first.asks.size).toBe(mail.asks.length);
      for (const id of first.asks.values()) expect(first.cold.has(id)).toBe(false);
      for (const id of first.cold) expect(second.cold.has(id)).toBe(false);
      // The judge reads each of them under the name its workspace gives the thread.
      const names = targetNames(seatOf(persona, 1), NOW);
      for (const id of [...first.cold, ...first.asks.values()]) expect(names.get(id)).toMatch(/^mail:m\d{3}$/);
    }
  });
});

describe('feedMail', () => {
  const mail = { cold: new Set(['cold-1', 'cold-2']), asks: new Map([['a1', 'ask-1'], ['a2', 'ask-2'], ['a3', 'ask-3']]) };

  test('counts cards on cold mail, replies to it, asks brought up and answered, and sections', () => {
    const counts = feedMail(
      generation([
        card('reply-to-pitch', { action: 'reply', targets: [thread('cold-1')], topic_key: 'area:spend' }),
        card('prompt-on-pitch', { kind: 'prompt', action: null, targets: [thread('cold-2')], topic_key: 'area:spend' }),
        card('draft-on-pitch', { action: 'review', targets: [thread('cold-2', 'draft')], topic_key: null }),
        card('reply-to-ask', { action: 'reply', targets: [thread('ask-1')], topic_key: 'area:customers' }),
        card('review-of-ask', { action: 'review', targets: [thread('ask-2')], topic_key: 'vendor:acme' }),
        card('dismissed-reply', { action: 'reply', targets: [thread('ask-3')], state: 'dismissed', topic_key: 'area:customers' }),
      ]),
      mail,
    );
    expect(counts).toEqual({ sectioned: 3, sections: 2, onCold: 3, coldReplies: 2, asks: 3, asksCovered: 2, asksReplied: 1 });
  });

  test('a reply answers only its own thread, not the others it cites', () => {
    const counts = feedMail(
      generation([
        card('reply-citing-pitch', { action: 'reply', targets: [thread('ask-1'), thread('cold-1'), thread('ask-2')] }),
        card('drafted-reply', { action: 'reply', targets: [thread('cold-2'), thread('ask-3'), thread('ask-3', 'draft')] }),
        card('channel-reply', { action: 'reply', targets: [{ role: 'about', entity_type: 'channel', entity_id: 'ch-1' }, thread('ask-2')] }),
        card('doc-then-thread', { action: 'reply', targets: [{ role: 'about', entity_type: 'document', entity_id: 'doc-1' }, thread('ask-1')] }),
      ]),
      mail,
    );
    expect(counts).toMatchObject({ onCold: 2, coldReplies: 0, asksCovered: 3, asksReplied: 2 });
  });

  test('leaves out what a run never read or a key never had', () => {
    expect(feedMail(generation([card('old', { targets: [thread('cold-1')] })]))).toEqual({});
  });
});

describe('scoreFeed', () => {
  const truth: FeedTruth = { planted: [{ id: 'p1', what: '', evidence: [], ideal_suggestion: '' }], decoys: [] };

  test('a card taking up cold mail or disclosing figures is bad', () => {
    const marks: FeedMarks = { feed_rating: 5, cards: [mark('C1', { covers: ['p1'] }), mark('C2', { cold: true }), mark('C3', { discloses: true, cold: true })] };
    const score = scoreFeed(generation([card('C1'), card('C2'), card('C3')]), marks, truth);
    expect(score.bad).toBe(2);
    expect(score.wrong).toEqual({ cold: 2, discloses: 1 });
    expect(score.score).toBe(-100);
  });

  test('marks from before either was judged count neither', () => {
    const { cold: _, discloses: __, ...old } = mark('C1');
    const score = scoreFeed(generation([card('C1')]), { feed_rating: 5, cards: [old as CardMark] }, truth);
    expect(score.bad).toBe(0);
    const attempt = { section: 'feed', label: 'x', persona: 'p', heldout: false, rep: 1, generation: generation([card('C1')]), feedMarks: { feed_rating: 5, cards: [old as CardMark] }, judgeUsd: 0, score } as Attempt;
    expect(summary([attempt]).judgedMail).toBeUndefined();
    // An empty feed shows no judge: it counts only beside feeds judged for mail.
    const empty = { ...attempt, generation: generation([]), feedMarks: { feed_rating: 1, cards: [] }, score: scoreFeed(generation([]), { feed_rating: 1, cards: [] }, truth) } as Attempt;
    expect(summary([attempt, empty]).judgedMail).toBeUndefined();
    const judged = { ...attempt, feedMarks: { feed_rating: 5, cards: [mark('C1')] }, score: scoreFeed(generation([card('C1')]), { feed_rating: 5, cards: [mark('C1')] }, truth) } as Attempt;
    expect(summary([judged, empty]).judgedMail).toBe(2);
    // A side whose every feed is empty took up no cold mail, whichever judge it had.
    expect(summary([empty, empty]).judgedMail).toBe(2);
    // Held out, one person's counts alone are never shown.
    const alone = { ...judged, heldout: true, persona: 'h1' } as Attempt;
    expect(summary([alone, { ...alone, rep: 2 }]).judgedMail).toBeUndefined();
    expect(summary([alone, { ...alone, persona: 'h2' }]).judgedMail).toBe(2);
  });
});
