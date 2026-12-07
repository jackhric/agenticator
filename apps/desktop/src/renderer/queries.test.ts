import { QueryClient } from '@tanstack/react-query';
import { describe, expect, it } from 'vitest';
import type { Attempt, BoardSnapshot, Card } from '@agt/protocol';
import { applyEvent, keys, upsertCard, upsertProject } from './queries.ts';

function card(id: string, column: Card['column'], attempts: Attempt[] = []): Card {
  return {
    task: { id, project: 'p1', title: id, prompt: '', base: 'main', archived: false },
    column,
    attempts,
  };
}

const attempt: Attempt = {
  id: 'a1',
  task: 't1',
  provider: 'fake',
  worktree: '/w',
  branch: 'agt/t1',
  session: 's1',
  state: 'running',
};

describe('upsertCard', () => {
  const board: BoardSnapshot = { seq: 5, cards: [card('t1', 'backlog'), card('t2', 'ready')] };

  it('replaces a known card in place and appends a new one', () => {
    const moved = upsertCard(board, card('t1', 'building'), 6);
    expect(moved.cards.map((c) => [c.task.id, c.column])).toEqual([
      ['t1', 'building'],
      ['t2', 'ready'],
    ]);
    expect(upsertCard(moved, card('t3', 'backlog'), 7).cards).toHaveLength(3);
  });

  it('never moves the sequence number backwards', () => {
    expect(upsertCard(board, card('t1', 'building'), 3).seq).toBe(5);
    expect(upsertCard(board, card('t1', 'building'), 9).seq).toBe(9);
  });
});

describe('upsertProject', () => {
  it('keeps one entry per project', () => {
    const project = { id: 'p1', name: 'repo', root: '/repo', default_branch: 'main' };
    const renamed = { ...project, name: 'renamed' };
    expect(upsertProject([project], renamed)).toEqual([renamed]);
  });
});

describe('applyEvent', () => {
  it('updates a loaded board and marks the card’s attempts stale', () => {
    const queryClient = new QueryClient();
    queryClient.setQueryData(keys.board('p1'), { seq: 1, cards: [card('t1', 'backlog')] });
    queryClient.setQueryData(keys.attempt('a1'), { attempt });

    applyEvent(queryClient, 2, {
      type: 'card_changed',
      project: 'p1',
      card: card('t1', 'building', [attempt]),
    });

    expect(queryClient.getQueryData<BoardSnapshot>(keys.board('p1'))?.cards[0]?.column).toBe(
      'building',
    );
    expect(queryClient.getQueryState(keys.attempt('a1'))?.isInvalidated).toBe(true);
  });

  it('leaves a board that was never loaded alone', () => {
    const queryClient = new QueryClient();
    applyEvent(queryClient, 2, { type: 'card_changed', project: 'p2', card: card('t9', 'ready') });
    expect(queryClient.getQueryData(keys.board('p2'))).toBeUndefined();
  });

  it('marks an attempt stale when its agent emits', () => {
    const queryClient = new QueryClient();
    queryClient.setQueryData(keys.attempt('a1'), { attempt });
    applyEvent(queryClient, 3, {
      type: 'agent',
      attempt: 'a1',
      event: { type: 'message', text: 'hi' },
    });
    expect(queryClient.getQueryState(keys.attempt('a1'))?.isInvalidated).toBe(true);
  });
});
