import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, fn, userEvent, within } from 'storybook/test';
import { TextArea, TextField } from './field.tsx';
import { Stack } from './stack.tsx';

const meta = {
  title: 'Primitives/Field',
  component: TextField,
  args: { label: 'Title', placeholder: 'Add a contributing guide', onChange: fn() },
} satisfies Meta<typeof TextField>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Text: Story = {
  play: async ({ args, canvasElement }) => {
    const input = within(canvasElement).getByLabelText('Title');
    await userEvent.type(input, 'Fix it');
    await expect(input).toHaveValue('Fix it');
    await expect(args.onChange).toHaveBeenCalled();
  },
};

export const Disabled: Story = { args: { disabled: true, defaultValue: 'Read only' } };

export const Area: Story = {
  render: () => (
    <Stack>
      <TextField label="Title" defaultValue="Add a contributing guide" />
      <TextArea label="Prompt" placeholder="What should the agent do?" />
    </Stack>
  ),
  play: async ({ canvasElement }) => {
    const area = within(canvasElement).getByLabelText('Prompt');
    await userEvent.type(area, 'Line one');
    await expect(area).toHaveValue('Line one');
  },
};
