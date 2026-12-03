import type { Meta, StoryObj } from '@storybook/react-vite';
import { Panel } from './panel.tsx';
import { Split } from './split.tsx';
import { Stack } from './stack.tsx';
import { Text } from './text.tsx';

const meta = {
  title: 'Layout/Split',
  component: Split,
  args: {
    start: (
      <Stack gap="xs">
        <Text weight="medium">Sidebar</Text>
        <Text tone="muted">Projects</Text>
      </Stack>
    ),
    children: <Panel>Main content</Panel>,
  },
  decorators: [
    (Story) => (
      <div className="h-pane-md">
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof Split>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Horizontal: Story = {};
export const Vertical: Story = { args: { orientation: 'vertical', size: 'sm' } };
