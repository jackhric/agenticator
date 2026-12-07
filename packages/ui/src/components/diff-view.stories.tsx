import type { Meta, StoryObj } from '@storybook/react-vite';
import { expect, within } from 'storybook/test';
import { DiffView } from './diff-view.tsx';

const patch = `diff --git a/CONTRIBUTING.md b/CONTRIBUTING.md
new file mode 100644
index 0000000..1d2e3f4
--- /dev/null
+++ b/CONTRIBUTING.md
@@ -0,0 +1,2 @@
+# Contributing
+Be kind.
diff --git a/README.md b/README.md
index 1111111..2222222 100644
--- a/README.md
+++ b/README.md
@@ -1,3 +1,3 @@
 # Agenticator
-Run agents.
+Run coding agents in git worktrees.
 See docs.
diff --git a/logo.png b/logo.png
index 4444444..5555555 100644
Binary files a/logo.png and b/logo.png differ
`;

const meta = {
  title: 'Patterns/DiffView',
  component: DiffView,
  args: { patch },
} satisfies Meta<typeof DiffView>;

export default meta;
type Story = StoryObj<typeof meta>;

export const Files: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const added = within(canvas.getByRole('region', { name: 'CONTRIBUTING.md' }));
    await expect(added.getByText('added')).toBeVisible();
    await expect(added.getByText('Be kind.')).toBeVisible();
    const changed = canvas.getByRole('region', { name: 'README.md' });
    await expect(changed).toHaveTextContent('Run agents.');
    await expect(changed).toHaveTextContent('Run coding agents in git worktrees.');
    await expect(canvas.getByText('Binary file.')).toBeVisible();
  },
};

export const Empty: Story = {
  args: { patch: '' },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText('No changes.')).toBeVisible();
  },
};
