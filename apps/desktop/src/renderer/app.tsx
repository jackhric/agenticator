import { useEffect, useState } from 'react';
import { Button, Code, Heading, Inline, Panel, Stack, Text } from '@agt/ui';

export function App() {
  const [folder, setFolder] = useState<string | null>(null);

  useEffect(() => window.api.onFolderOpened(setFolder), []);

  return (
    <Stack gap="lg">
      <Panel>
        <Stack gap="md">
          <Heading level={1} size="2xl">
            Agenticator
          </Heading>
          <Text tone="muted" as="p">
            Run coding agents in git worktrees.
          </Text>
          <Inline>
            <Button
              onClick={() => {
                void window.api.openFolder();
              }}
            >
              Open Folder…
            </Button>
          </Inline>
          <Inline>
            <Text tone="muted">Folder</Text>
            {folder === null ? (
              <Text data-testid="folder-empty">None selected</Text>
            ) : (
              <Code data-testid="folder-path">{folder}</Code>
            )}
          </Inline>
        </Stack>
      </Panel>
    </Stack>
  );
}
