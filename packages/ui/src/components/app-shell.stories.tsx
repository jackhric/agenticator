import type { Meta, StoryObj } from '@storybook/react-vite';
import { AppShell } from './app-shell.tsx';
import { Split } from './split.tsx';
import { Stack } from './stack.tsx';
import { Text } from './text.tsx';
import { Toolbar } from './toolbar.tsx';

const meta = {
  title: 'Layout/AppShell',
  component: AppShell,
  parameters: { layout: 'fullscreen' },
} satisfies Meta<typeof AppShell>;

export default meta;
type Story = StoryObj<typeof meta>;

export const ToolbarOverSplit: Story = {
  render: () => (
    <AppShell>
      <Toolbar>
        <Text weight="medium">Agenticator</Text>
      </Toolbar>
      <Split
        start={
          <Stack padding="md">
            <Text tone="muted">Start pane</Text>
          </Stack>
        }
      >
        <Stack padding="md">
          <Text>Main pane fills the rest of the window.</Text>
        </Stack>
      </Split>
    </AppShell>
  ),
};
