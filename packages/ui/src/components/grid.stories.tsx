import type { Meta, StoryObj } from '@storybook/react-vite';
import { Grid } from './grid.tsx';
import { Panel } from './panel.tsx';
import { Text } from './text.tsx';

const cells = ['One', 'Two', 'Three', 'Four', 'Five', 'Six'].map((label) => (
  <Panel key={label} padding="sm">
    <Text>{label}</Text>
  </Panel>
));

const meta = {
  title: 'Layout/Grid',
  component: Grid,
  args: { children: cells },
} satisfies Meta<typeof Grid>;

export default meta;
type Story = StoryObj<typeof meta>;

export const TwoColumns: Story = {};
export const ThreeColumns: Story = { args: { columns: 3, gap: 'lg' } };
