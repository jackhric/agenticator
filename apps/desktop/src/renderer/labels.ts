import type { AttemptState, Column } from '@agt/protocol';
import type { BadgeProps } from '@agt/ui';

export const columnLabels: Record<Column, string> = {
  backlog: 'Backlog',
  building: 'Building',
  validating: 'Validating',
  in_review: 'In Review',
  ready: 'Ready',
  archived: 'Archived',
};

export const boardColumns: readonly Column[] = ['building', 'validating', 'in_review', 'ready'];

export const attemptLabels: Record<AttemptState, string> = {
  running: 'Running',
  interrupted: 'Interrupted',
  validating: 'Validating',
  in_review: 'In review',
  merged: 'Merged',
  failed: 'Failed',
};

export const attemptTones: Record<AttemptState, NonNullable<BadgeProps['tone']>> = {
  running: 'accent',
  interrupted: 'warning',
  validating: 'accent',
  in_review: 'warning',
  merged: 'success',
  failed: 'danger',
};
