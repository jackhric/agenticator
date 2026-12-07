import type { Meta, StoryObj } from '@storybook/react-vite';
import { Badge } from './badge.tsx';
import { Inline } from './inline.tsx';

const meta = {
  title: 'Primitives/Badge',
  component: Badge,
  args: { children: 'Running' },
} satisfies Meta<typeof Badge>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Neutral: Story = {};

export const Tones: Story = {
  render: () => (
    <Inline>
      <Badge tone="neutral">Interrupted</Badge>
      <Badge tone="accent">Running</Badge>
      <Badge tone="success">Merged</Badge>
      <Badge tone="warning">In review</Badge>
      <Badge tone="danger">Failed</Badge>
    </Inline>
  ),
};
