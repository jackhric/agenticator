import { createContext, use, useEffect, useState, type ReactNode } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import type { RpcClient } from '@agt/protocol';
import { Button, Heading, Stack, Text } from '@agt/ui';
import { connectLocalDaemon } from './host.ts';
import { applyEvent, errorMessage } from './queries.ts';

type Connection =
  | { status: 'connecting' }
  | { status: 'ready'; client: RpcClient }
  | { status: 'failed'; message: string };

const DaemonContext = createContext<RpcClient | null>(null);

export function useDaemon(): RpcClient {
  const client = use(DaemonContext);
  if (client === null) throw new Error('useDaemon outside DaemonProvider');
  return client;
}

export function DaemonProvider({ children }: { children: ReactNode }) {
  const [generation, setGeneration] = useState(0);
  return (
    <DaemonConnection
      key={generation}
      onReconnect={() => {
        setGeneration((count) => count + 1);
      }}
    >
      {children}
    </DaemonConnection>
  );
}

function DaemonConnection({
  children,
  onReconnect,
}: {
  children: ReactNode;
  onReconnect: () => void;
}) {
  const queryClient = useQueryClient();
  const [connection, setConnection] = useState<Connection>({ status: 'connecting' });

  useEffect(() => {
    let cancelled = false;
    let connected: RpcClient | null = null;
    connectLocalDaemon()
      .then((client) => {
        if (cancelled) {
          client.close();
          return;
        }
        connected = client;
        client.onEvent(({ seq, event }) => {
          applyEvent(queryClient, seq, event);
        });
        client.onClose(() => {
          if (!cancelled) setConnection({ status: 'failed', message: 'The daemon disconnected.' });
        });
        setConnection({ status: 'ready', client });
      })
      .catch((error: unknown) => {
        if (!cancelled) setConnection({ status: 'failed', message: errorMessage(error) });
      });
    return () => {
      cancelled = true;
      connected?.close();
    };
  }, [queryClient]);

  if (connection.status === 'ready') {
    return <DaemonContext value={connection.client}>{children}</DaemonContext>;
  }
  return (
    <Stack padding="xl" gap="md" align="start">
      <Heading level={1} size="xl">
        Agenticator
      </Heading>
      {connection.status === 'connecting' ? (
        <Text tone="muted">Connecting to the daemon…</Text>
      ) : (
        <>
          <Text tone="danger" role="alert">
            {connection.message}
          </Text>
          <Button
            onClick={() => {
              queryClient.clear();
              onReconnect();
            }}
          >
            Reconnect
          </Button>
        </>
      )}
    </Stack>
  );
}
