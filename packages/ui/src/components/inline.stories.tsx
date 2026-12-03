import type { Meta, StoryObj } from '@storybook/react-vite';
import { Inline } from './inline.tsx';
import { Panel } from './panel.tsx';
import { Text } from './text.tsx';

const meta = {
  title: 'Layout/Inline',
  component: Inline,
  args: {
    children: [
      <Panel key="a" padding="sm">
        <Text>One</Text>
      </Panel>,
      <Panel key="b" padding="sm">
        <Text>Two</Text>
      </Panel>,
      <Panel key="c" padding="sm">
        <Text>Three</Text>
      </Panel>,
    ],
  },
} satisfies Meta<typeof Inline>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
export const SpaceBetween: Story = { args: { justify: 'between' } };
