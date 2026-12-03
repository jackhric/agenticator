import type { Meta, StoryObj } from '@storybook/react-vite';
import { Heading } from './heading.tsx';
import { Panel } from './panel.tsx';
import { Stack } from './stack.tsx';
import { Text } from './text.tsx';

const meta = {
  title: 'Layout/Panel',
  component: Panel,
  args: {
    children: (
      <Stack gap="xs">
        <Heading size="base">Panel</Heading>
        <Text tone="muted">A bordered container for grouped content.</Text>
      </Stack>
    ),
  },
} satisfies Meta<typeof Panel>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Surface: Story = {};
export const Raised: Story = { args: { variant: 'raised' } };
export const Inset: Story = { args: { variant: 'inset' } };
