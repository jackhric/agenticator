import { useState, type FormEvent } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import type { Card, Column, Project } from '@agt/protocol';
import {
  Badge,
  Board,
  BoardCard,
  BoardColumn,
  Button,
  Code,
  Dialog,
  Inline,
  Stack,
  Text,
  TextArea,
  TextField,
  Toolbar,
} from '@agt/ui';
import { useDaemon } from './daemon.tsx';
import { attemptLabels, attemptTones, boardColumns, columnLabels } from './labels.ts';
import { errorMessage, keys } from './queries.ts';
import { TaskView } from './task.tsx';

function NewTaskDialog({ project, onClose }: { project: Project; onClose: () => void }) {
  const client = useDaemon();
  const [title, setTitle] = useState('');
  const [prompt, setPrompt] = useState('');
  const create = useMutation({
    mutationFn: async () => {
      const task = await client.call('task.create', {
        project: project.id,
        title: title.trim(),
        prompt,
        base: null,
      });
      await client.call('task.start', { task: task.id });
    },
    onSuccess: onClose,
  });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    create.mutate();
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title="New task"
      description={`An agent starts on a new branch from ${project.default_branch}.`}
    >
      <form onSubmit={submit}>
        <Stack>
          <TextField
            label="Title"
            value={title}
            required
            onChange={(event) => {
              setTitle(event.target.value);
            }}
          />
          <TextArea
            label="Prompt"
            value={prompt}
            required
            onChange={(event) => {
              setPrompt(event.target.value);
            }}
          />
          {create.isError ? (
            <Text tone="danger" role="alert">
              {errorMessage(create.error)}
            </Text>
          ) : null}
          <Inline justify="end">
            <Button type="button" variant="secondary" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={create.isPending || title.trim() === ''}>
              Create and start
            </Button>
          </Inline>
        </Stack>
      </form>
    </Dialog>
  );
}

function columnsToShow(cards: readonly Card[]): readonly Column[] {
  return cards.some((card) => card.column === 'backlog')
    ? ['backlog', ...boardColumns]
    : boardColumns;
}

export function ProjectView({ project }: { project: Project }) {
  const client = useDaemon();
  const [creating, setCreating] = useState(false);
  const [openTask, setOpenTask] = useState<string | null>(null);
  const board = useQuery({
    queryKey: keys.board(project.id),
    queryFn: () => client.call('board.subscribe', { project: project.id }),
  });

  const cards = board.data?.cards ?? [];
  const opened = cards.find((card) => card.task.id === openTask);
  if (opened !== undefined) {
    return (
      <TaskView
        card={opened}
        onBack={() => {
          setOpenTask(null);
        }}
      />
    );
  }

  return (
    <>
      <Toolbar justify="between">
        <Inline>
          <Code>{project.root}</Code>
          <Text tone="muted" size="sm">
            {project.default_branch}
          </Text>
        </Inline>
        <Button
          size="sm"
          onClick={() => {
            setCreating(true);
          }}
        >
          New task
        </Button>
      </Toolbar>
      {board.isError ? (
        <Stack padding="lg">
          <Text tone="danger" role="alert">
            {errorMessage(board.error)}
          </Text>
        </Stack>
      ) : (
        <Board>
          {columnsToShow(cards).map((column) => {
            const inColumn = cards.filter((card) => card.column === column);
            return (
              <BoardColumn key={column} title={columnLabels[column]} count={inColumn.length}>
                {inColumn.map((card) => {
                  const attempt = card.attempts.at(-1);
                  return (
                    <BoardCard
                      key={card.task.id}
                      title={card.task.title}
                      onClick={() => {
                        setOpenTask(card.task.id);
                      }}
                    >
                      {attempt === undefined ? null : (
                        <Badge tone={attemptTones[attempt.state]}>
                          {attemptLabels[attempt.state]}
                        </Badge>
                      )}
                    </BoardCard>
                  );
                })}
              </BoardColumn>
            );
          })}
        </Board>
      )}
      {creating ? (
        <NewTaskDialog
          project={project}
          onClose={() => {
            setCreating(false);
          }}
        />
      ) : null}
    </>
  );
}
