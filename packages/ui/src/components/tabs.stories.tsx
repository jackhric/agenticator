import { useState } from 'react';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, userEvent, within } from 'storybook/test';
import { Button } from './button.tsx';
import { Stack } from './stack.tsx';
import { Tabs } from './tabs.tsx';
import { Text } from './text.tsx';

const items = [
  { value: 'agenticator', label: 'agenticator' },
  { value: 'website', label: 'website' },
];

function Example({ empty = false }: { empty?: boolean }) {
  const [value, setValue] = useState<string | undefined>(empty ? undefined : 'agenticator');
  return (
    <Tabs
      label="Projects"
      items={empty ? [] : items}
      value={value}
      onValueChange={setValue}
      actions={<Button size="sm">Open Folder…</Button>}
    >
      <Stack padding="lg">
        <Text>{value === undefined ? 'No project open' : `Board for ${value}`}</Text>
      </Stack>
    </Tabs>
  );
}

const meta = {
  title: 'Navigation/Tabs',
  component: Example,
} satisfies Meta<typeof Example>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Switches: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole('tabpanel')).toHaveTextContent('Board for agenticator');
    await userEvent.click(canvas.getByRole('tab', { name: 'website' }));
    await expect(canvas.getByRole('tab', { name: 'website' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(canvas.getByRole('tabpanel')).toHaveTextContent('Board for website');
  },
};

export const Empty: Story = { args: { empty: true } };
