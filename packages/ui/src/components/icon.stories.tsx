import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, within } from 'storybook/test';
import { Grid } from './grid.tsx';
import { Icon, iconNames } from './icon.tsx';
import { Inline } from './inline.tsx';
import { Stack } from './stack.tsx';
import { Text } from './text.tsx';

const meta = {
  title: 'Primitives/Icon',
  component: Icon,
  args: { name: 'check' },
} satisfies Meta<typeof Icon>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Default: Story = {};

export const Labelled: Story = {
  args: { label: 'Done' },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole('img', { name: 'Done' })).toBeVisible();
  },
};

export const Sizes: Story = {
  render: () => (
    <Inline>
      <Icon name="folder" size="sm" />
      <Icon name="folder" size="md" />
      <Icon name="folder" size="lg" />
    </Inline>
  ),
};

export const Catalog: Story = {
  render: () => (
    <Grid columns={4}>
      {iconNames.map((name) => (
        <Stack key={name} gap="xs" align="center">
          <Icon name={name} size="lg" />
          <Text size="xs" tone="muted">
            {name}
          </Text>
        </Stack>
      ))}
    </Grid>
  ),
};
