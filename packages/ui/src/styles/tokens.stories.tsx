import type { Meta, StoryObj } from '@storybook/react-vite';
import { Grid } from '../components/grid.tsx';
import { Heading } from '../components/heading.tsx';
import { Inline } from '../components/inline.tsx';
import { Stack } from '../components/stack.tsx';
import { Text } from '../components/text.tsx';

const colors = [
  ['canvas', 'bg-canvas'],
  ['surface', 'bg-surface'],
  ['raised', 'bg-raised'],
  ['hover', 'bg-hover'],
  ['foreground', 'bg-foreground'],
  ['muted', 'bg-muted'],
  ['border', 'bg-border'],
  ['accent', 'bg-accent'],
  ['accent-foreground', 'bg-accent-foreground'],
  ['danger', 'bg-danger'],
  ['danger-foreground', 'bg-danger-foreground'],
  ['success', 'bg-success'],
  ['warning', 'bg-warning'],
] as const;

const spacing = [
  ['xs', 'w-xs'],
  ['sm', 'w-sm'],
  ['md', 'w-md'],
  ['lg', 'w-lg'],
  ['xl', 'w-xl'],
  ['2xl', 'w-2xl'],
  ['3xl', 'w-3xl'],
] as const;

const radii = [
  ['sm', 'rounded-sm'],
  ['md', 'rounded-md'],
  ['lg', 'rounded-lg'],
  ['full', 'rounded-full'],
] as const;

const type = [
  ['xs', 'text-xs'],
  ['sm', 'text-sm'],
  ['base', 'text-base'],
  ['lg', 'text-lg'],
  ['xl', 'text-xl'],
  ['2xl', 'text-2xl'],
] as const;

const shadows = [
  ['raised', 'shadow-raised'],
  ['overlay', 'shadow-overlay'],
] as const;

function Tokens() {
  return (
    <Stack gap="xl">
      <Stack>
        <Heading>Colour</Heading>
        <Grid columns={4}>
          {colors.map(([name, swatch]) => (
            <Stack key={name} gap="xs">
              <div className={`${swatch} h-control-lg rounded-md border`} />
              <Text size="xs" tone="muted">
                {name}
              </Text>
            </Stack>
          ))}
        </Grid>
      </Stack>
      <Stack>
        <Heading>Spacing</Heading>
        {spacing.map(([name, bar]) => (
          <Inline key={name}>
            <div className={`${bar} h-sm bg-accent`} />
            <Text size="xs" tone="muted">
              {name}
            </Text>
          </Inline>
        ))}
      </Stack>
      <Stack>
        <Heading>Radius</Heading>
        <Inline gap="lg">
          {radii.map(([name, shape]) => (
            <Stack key={name} gap="xs" align="center">
              <div className={`${shape} size-control-lg border bg-raised`} />
              <Text size="xs" tone="muted">
                {name}
              </Text>
            </Stack>
          ))}
        </Inline>
      </Stack>
      <Stack>
        <Heading>Type scale</Heading>
        {type.map(([name, size]) => (
          <p key={name} className={size}>
            {name}: The quick brown fox
          </p>
        ))}
      </Stack>
      <Stack>
        <Heading>Shadow</Heading>
        <Inline gap="lg">
          {shadows.map(([name, shadow]) => (
            <Stack key={name} gap="xs" align="center">
              <div className={`${shadow} size-control-lg rounded-md bg-surface`} />
              <Text size="xs" tone="muted">
                {name}
              </Text>
            </Stack>
          ))}
        </Inline>
      </Stack>
      <Stack>
        <Heading>Motion</Heading>
        <Text tone="muted">
          Default transition 120ms on ease-standard (cubic-bezier(0.2, 0, 0, 1)).
        </Text>
      </Stack>
    </Stack>
  );
}

const meta = {
  title: 'Foundations/Tokens',
  component: Tokens,
} satisfies Meta<typeof Tokens>;

export default meta;
type Story = StoryObj<typeof meta>;

export const All: Story = {};
