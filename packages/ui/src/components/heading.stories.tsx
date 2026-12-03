import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, within } from 'storybook/test';
import { Heading } from './heading.tsx';

const meta = {
  title: 'Typography/Heading',
  component: Heading,
  args: { children: 'Board' },
} satisfies Meta<typeof Heading>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('heading', { level: 2 })).toBeVisible();
  },
};
export const LevelOneLarge: Story = { args: { level: 1, size: '2xl' } };
