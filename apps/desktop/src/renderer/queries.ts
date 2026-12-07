import type { QueryClient } from '@tanstack/react-query';
import type { BoardSnapshot, Card, Event, Project } from '@agt/protocol';

export const keys = {
  projects: ['projects'] as const,
  board: (project: string) => ['board', project] as const,
  attempt: (attempt: string) => ['attempt', attempt] as const,
};

export function upsertCard(board: BoardSnapshot, card: Card, seq: number): BoardSnapshot {
  const known = board.cards.some((existing) => existing.task.id === card.task.id);
  const cards = known
    ? board.cards.map((existing) => (existing.task.id === card.task.id ? card : existing))
    : [...board.cards, card];
  return { seq: Math.max(board.seq, seq), cards };
}

export function upsertProject(projects: readonly Project[], project: Project): Project[] {
  return [...projects.filter((existing) => existing.id !== project.id), project];
}

/**
 * Attempt details are refetched, not patched: a detail fetched while events are
 * in flight may or may not already contain them, so appending could duplicate.
 */
export function applyEvent(queryClient: QueryClient, seq: number, event: Event): void {
  switch (event.type) {
    case 'card_changed': {
      queryClient.setQueryData<BoardSnapshot>(keys.board(event.project), (board) =>
        board === undefined ? board : upsertCard(board, event.card, seq),
      );
      for (const attempt of event.card.attempts) {
        void queryClient.invalidateQueries({ queryKey: keys.attempt(attempt.id) });
      }
      break;
    }
    case 'agent':
    case 'permission_requested': {
      void queryClient.invalidateQueries({ queryKey: keys.attempt(event.attempt) });
      break;
    }
  }
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
