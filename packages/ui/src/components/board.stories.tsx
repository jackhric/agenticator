import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, userEvent, within } from 'storybook/test';
import { Badge } from './badge.tsx';
import { Board, BoardCard, BoardColumn } from './board.tsx';

const meta = {
  title: 'Patterns/Board',
  component: BoardCard,
  args: { title: 'Add CONTRIBUTING.md', onClick: fn() },
  render: (args) => (
    <Board>
      <BoardColumn title="Building" count={1}>
        <BoardCard {...args}>
          <Badge tone="accent">Running</Badge>
        </BoardCard>
      </BoardColumn>
      <BoardColumn title="Validating" count={0} />
      <BoardColumn title="In Review" count={1}>
        <BoardCard title="Fix the socket path">
          <Badge tone="warning">In review</Badge>
        </BoardCard>
      </BoardColumn>
      <BoardColumn title="Ready" count={0} />
    </Board>
  ),
} satisfies Meta<typeof BoardCard>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Columns: Story = {
  play: async ({ args, canvasElement }) => {
    const building = within(within(canvasElement).getByRole('region', { name: 'Building' }));
    await userEvent.click(building.getByRole('button', { name: /Add CONTRIBUTING.md/ }));
    await expect(args.onClick).toHaveBeenCalledOnce();
  },
};
