import { useEffect, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { Project } from '@agt/protocol';
import { Button, Heading, Inline, Stack, Tabs, Text } from '@agt/ui';
import { useDaemon } from './daemon.tsx';
import { ProjectView } from './project.tsx';
import { errorMessage, keys, upsertProject } from './queries.ts';

function openFolder() {
  void window.api.openFolder();
}

export function App() {
  const client = useDaemon();
  const queryClient = useQueryClient();
  const [selected, setSelected] = useState<string>();
  const [openError, setOpenError] = useState<string | null>(null);
  const projects = useQuery({
    queryKey: keys.projects,
    queryFn: () => client.call('project.list', null),
  });

  useEffect(
    () =>
      window.api.onFolderOpened((root) => {
        setOpenError(null);
        client
          .call('project.open', { root })
          .then((project) => {
            queryClient.setQueryData<Project[]>(keys.projects, (known) =>
              upsertProject(known ?? [], project),
            );
            setSelected(project.id);
          })
          .catch((error: unknown) => {
            setOpenError(errorMessage(error));
          });
      }),
    [client, queryClient],
  );

  const list = projects.data ?? [];
  const current = list.find((project) => project.id === selected) ?? list[0];

  return (
    <Tabs
      label="Projects"
      items={list.map((project) => ({ value: project.id, label: project.name }))}
      value={current?.id}
      onValueChange={setSelected}
      actions={
        <Button size="sm" variant="secondary" onClick={openFolder}>
          Open Folder…
        </Button>
      }
    >
      {openError === null ? null : (
        <Inline justify="between">
          <Text tone="danger" role="alert">
            {openError}
          </Text>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              setOpenError(null);
            }}
          >
            Dismiss
          </Button>
        </Inline>
      )}
      {projects.isError ? (
        <Stack padding="xl">
          <Text tone="danger" role="alert">
            {errorMessage(projects.error)}
          </Text>
        </Stack>
      ) : current === undefined ? (
        <Stack padding="xl" gap="md" align="start">
          <Heading level={1} size="xl">
            Agenticator
          </Heading>
          <Text tone="muted" data-testid="no-project">
            Open a git repository to start running agents in it.
          </Text>
          <Button onClick={openFolder}>Open Folder…</Button>
        </Stack>
      ) : (
        <ProjectView key={current.id} project={current} />
      )}
    </Tabs>
  );
}
