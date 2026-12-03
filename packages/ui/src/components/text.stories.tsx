import type { Meta, StoryObj } from '@storybook/react-vite';
import { Stack } from './stack.tsx';
import { Text } from './text.tsx';

const meta = {
  title: 'Typography/Text',
  component: Text,
  args: { children: 'The attempt finished without errors.' },
} satisfies Meta<typeof Text>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Tones: Story = {
  render: () => (
    <Stack gap="xs">
      <Text>Default</Text>
      <Text tone="muted">Muted</Text>
      <Text tone="danger">Danger</Text>
      <Text tone="success">Success</Text>
      <Text tone="warning">Warning</Text>
    </Stack>
  ),
};
