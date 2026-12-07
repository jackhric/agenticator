import type { Meta, StoryObj } from '@storybook/react-vite';
import { CodeBlock } from './code-block.tsx';

const meta = {
  title: 'Typography/CodeBlock',
  component: CodeBlock,
  args: { children: '{\n  "file_path": "CONTRIBUTING.md",\n  "content": "Be kind.\\n"\n}' },
} satisfies Meta<typeof CodeBlock>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};
export const Long: Story = { args: { children: 'line of output\n'.repeat(60) } };
