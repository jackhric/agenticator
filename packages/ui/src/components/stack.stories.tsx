import type { Meta, StoryObj } from '@storybook/react-vite';
import { Panel } from './panel.tsx';
import { Stack } from './stack.tsx';
import { Text } from './text.tsx';

const meta = {
  title: 'Layout/Stack',
  component: Stack,
  args: {
    children: [
      <Panel key="a" padding="sm">
        <Text>First</Text>
      </Panel>,
      <Panel key="b" padding="sm">
        <Text>Second</Text>
      </Panel>,
      <Panel key="c" padding="sm">
        <Text>Third</Text>
      </Panel>,
    ],
  },
} satisfies Meta<typeof Stack>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
export const TightCentered: Story = { args: { gap: 'xs', align: 'center' } };
