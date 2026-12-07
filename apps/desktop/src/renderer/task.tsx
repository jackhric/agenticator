import { useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import type { AgentEvent, Attempt, Card, Decision, PermissionRequest } from '@agt/protocol';
import {
  Badge,
  Button,
  CodeBlock,
  Dialog,
  DiffView,
  Heading,
  Icon,
  Inline,
  Panel,
  Split,
  Stack,
  Text,
  TextArea,
  Toolbar,
} from '@agt/ui';
import { useDaemon } from './daemon.tsx';
import { attemptLabels, attemptTones, columnLabels } from './labels.ts';
import { errorMessage, keys } from './queries.ts';

function prettyJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}

function TranscriptEntry({ event }: { event: AgentEvent }) {
  switch (event.type) {
    case 'session_started':
      return (
        <Text tone="muted" size="sm">
          Session started{event.model === null ? '' : ` on ${event.model}`}
        </Text>
      );
    case 'message':
      return (
        <Text as="p" whitespace="pre">
          {event.text}
        </Text>
      );
    case 'tool_use':
      return (
        <Stack gap="xs">
          <Text size="sm" weight="medium">
            {event.name}
          </Text>
          <CodeBlock>{prettyJson(event.input_json)}</CodeBlock>
        </Stack>
      );
    case 'tool_result':
      return (
        <Stack gap="xs">
          <Text size="sm" tone={event.is_error ? 'danger' : 'muted'}>
            {event.is_error ? 'Tool failed' : 'Tool result'}
          </Text>
          {event.output === '' ? null : <CodeBlock>{event.output}</CodeBlock>}
        </Stack>
      );
    case 'permission_requested':
      return (
        <Text tone="muted" size="sm">
          Asked permission to use {event.tool}
        </Text>
      );
    case 'usage':
      return (
        <Text tone="muted" size="xs">
          {event.input_tokens} tokens in, {event.output_tokens} out, $
          {(event.cost_micro_usd / 1_000_000).toFixed(4)}
        </Text>
      );
    case 'turn_finished':
      return (
        <Text tone={event.outcome === 'failed' ? 'danger' : 'muted'} size="sm">
          Turn {event.outcome}
          {event.summary === '' ? '' : `: ${event.summary}`}
        </Text>
      );
  }
  return (
    <Text tone={event.error === null ? 'muted' : 'danger'} size="sm">
      Agent exited{event.error === null ? '' : `: ${event.error}`}
    </Text>
  );
}

function PermissionCard({ attempt, request }: { attempt: string; request: PermissionRequest }) {
  const client = useDaemon();
  const queryClient = useQueryClient();
  const answer = useMutation({
    mutationFn: (decision: Decision) =>
      client.call('permission.answer', { request: request.request, decision }),
    onSettled: () => queryClient.invalidateQueries({ queryKey: keys.attempt(attempt) }),
  });
  return (
    <Panel variant="raised" padding="md" aria-label={`Permission request: ${request.tool}`}>
      <Stack gap="sm">
        <Inline>
          <Icon name="alert-triangle" />
          <Text weight="medium">Permission needed: {request.tool}</Text>
        </Inline>
        {request.description === '' ? null : <Text size="sm">{request.description}</Text>}
        <CodeBlock>{prettyJson(request.input_json)}</CodeBlock>
        {answer.isError ? (
          <Text tone="danger" role="alert">
            {errorMessage(answer.error)}
          </Text>
        ) : null}
        <Inline justify="end">
          <Button
            size="sm"
            variant="secondary"
            disabled={answer.isPending}
            onClick={() => {
              answer.mutate({ behavior: 'deny', message: 'Denied by the user.' });
            }}
          >
            Deny
          </Button>
          <Button
            size="sm"
            disabled={answer.isPending}
            onClick={() => {
              answer.mutate({ behavior: 'allow' });
            }}
          >
            Allow
          </Button>
        </Inline>
      </Stack>
    </Panel>
  );
}

function RejectDialog({ attempt, onClose }: { attempt: Attempt; onClose: () => void }) {
  const client = useDaemon();
  const [feedback, setFeedback] = useState('');
  const reject = useMutation({
    mutationFn: () => client.call('attempt.reject', { attempt: attempt.id, feedback }),
    onSuccess: onClose,
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    reject.mutate();
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title="Reject and send back"
      description="The agent continues in the same worktree with your feedback."
    >
      <form onSubmit={submit}>
        <Stack>
          <TextArea
            label="Feedback"
            value={feedback}
            required
            onChange={(event) => {
              setFeedback(event.target.value);
            }}
          />
          {reject.isError ? (
            <Text tone="danger" role="alert">
              {errorMessage(reject.error)}
            </Text>
          ) : null}
          <Inline justify="end">
            <Button type="button" variant="secondary" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="danger" disabled={reject.isPending}>
              Reject
            </Button>
          </Inline>
        </Stack>
      </form>
    </Dialog>
  );
}

function AttemptActions({ card, attempt }: { card: Card; attempt: Attempt | undefined }) {
  const client = useDaemon();
  const [rejecting, setRejecting] = useState(false);
  const act = useMutation({
    mutationFn: (action: 'start' | 'approve' | 'resume') => {
      if (action === 'start' || attempt === undefined) {
        return client.call('task.start', { task: card.task.id });
      }
      return client.call(`attempt.${action}`, { attempt: attempt.id });
    },
  });
  const button = (action: 'start' | 'approve' | 'resume', label: string) => (
    <Button
      size="sm"
      disabled={act.isPending}
      onClick={() => {
        act.mutate(action);
      }}
    >
      {label}
    </Button>
  );
  return (
    <Inline>
      {act.isError ? (
        <Text tone="danger" size="sm" role="alert">
          {errorMessage(act.error)}
        </Text>
      ) : null}
      {attempt === undefined ? button('start', 'Start') : null}
      {attempt?.state === 'interrupted' ? button('resume', 'Resume') : null}
      {attempt?.state === 'in_review' ? (
        <>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => {
              setRejecting(true);
            }}
          >
            Reject…
          </Button>
          {button('approve', 'Approve')}
        </>
      ) : null}
      {rejecting && attempt !== undefined ? (
        <RejectDialog
          attempt={attempt}
          onClose={() => {
            setRejecting(false);
          }}
        />
      ) : null}
    </Inline>
  );
}

function AttemptPanes({ attempt }: { attempt: Attempt }) {
  const client = useDaemon();
  const detail = useQuery({
    queryKey: keys.attempt(attempt.id),
    queryFn: () => client.call('attempt.get', { attempt: attempt.id }),
  });
  if (detail.isError) {
    return (
      <Stack padding="lg">
        <Text tone="danger" role="alert">
          {errorMessage(detail.error)}
        </Text>
      </Stack>
    );
  }
  const transcript = detail.data?.transcript ?? [];
  return (
    <Split
      size="lg"
      start={
        <Stack padding="md" aria-label="Transcript" role="log">
          <Heading size="sm">Transcript</Heading>
          {transcript.length === 0 ? (
            <Text tone="muted" size="sm">
              Nothing yet.
            </Text>
          ) : null}
          {transcript.map((event, index) => (
            // oxlint-disable-next-line react/no-array-index-key -- the transcript is append-only and events carry no id
            <TranscriptEntry key={index} event={event} />
          ))}
          {(detail.data?.pending_permissions ?? []).map((request) => (
            <PermissionCard key={request.request} attempt={attempt.id} request={request} />
          ))}
        </Stack>
      }
    >
      <Stack padding="md">
        <Heading size="sm">Changes on {attempt.branch}</Heading>
        <DiffView patch={detail.data?.diff ?? ''} />
      </Stack>
    </Split>
  );
}

export function TaskView({ card, onBack }: { card: Card; onBack: () => void }) {
  const attempt = card.attempts.at(-1);
  return (
    <>
      <Toolbar justify="between">
        <Inline>
          <Button size="sm" variant="ghost" onClick={onBack}>
            <Icon name="arrow-left" />
            Board
          </Button>
          <Heading level={1} size="base">
            {card.task.title}
          </Heading>
          <Badge data-testid="task-column">{columnLabels[card.column]}</Badge>
          {attempt === undefined ? null : (
            <Badge tone={attemptTones[attempt.state]}>{attemptLabels[attempt.state]}</Badge>
          )}
        </Inline>
        <AttemptActions card={card} attempt={attempt} />
      </Toolbar>
      {attempt === undefined ? (
        <Stack padding="lg">
          <Text as="p" whitespace="pre">
            {card.task.prompt}
          </Text>
        </Stack>
      ) : (
        <AttemptPanes key={attempt.id} attempt={attempt} />
      )}
    </>
  );
}
