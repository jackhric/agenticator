import type { Meta, StoryObj } from '@storybook/react-vite';
import { Button } from './button.tsx';
import { Icon } from './icon.tsx';
import { Text } from './text.tsx';
import { Toolbar } from './toolbar.tsx';

const meta = {
  title: 'Layout/Toolbar',
  component: Toolbar,
  args: {
    justify: 'between',
    children: [
      <Text key="title" weight="medium">
        Tasks
      </Text>,
      <Button key="add" size="sm">
        <Icon name="plus" size="sm" />
        New task
      </Button>,
    ],
  },
} satisfies Meta<typeof Toolbar>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Top: Story = {};
export const Bottom: Story = { args: { edge: 'bottom' } };
