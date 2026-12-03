import type { Meta, StoryObj } from '@storybook/react-vite';
import { Code } from './code.tsx';

const meta = {
  title: 'Typography/Code',
  component: Code,
  args: { children: 'git worktree add' },
} satisfies Meta<typeof Code>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
