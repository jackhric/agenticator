import { describe, expect, it } from 'vitest';
import { parsePatch } from './patch.ts';

const patch = `diff --git a/CONTRIBUTING.md b/CONTRIBUTING.md
new file mode 100644
index 0000000..1d2e3f4
--- /dev/null
+++ b/CONTRIBUTING.md
@@ -0,0 +1,2 @@
+Be kind.
+--- not a header
diff --git a/README.md b/README.md
index 1111111..2222222 100644
--- a/README.md
+++ b/README.md
@@ -1,3 +1,3 @@
 # Title
-old line
+new line
 tail
@@ -10 +10 @@ fn main()
-x
\\ No newline at end of file
+y
diff --git a/old.txt b/new.txt
similarity index 100%
rename from old.txt
rename to new.txt
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
index 3333333..0000000
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/logo.png b/logo.png
index 4444444..5555555 100644
Binary files a/logo.png and b/logo.png differ
`;

describe('parsePatch', () => {
  it('returns nothing for an empty diff', () => {
    expect(parsePatch('')).toEqual([]);
  });

  it('splits a diff into files with each side of every hunk', () => {
    expect(parsePatch(patch)).toEqual([
      {
        path: 'CONTRIBUTING.md',
        status: 'added',
        binary: false,
        original: '@@ -0,0 +1,2 @@\n',
        modified: '@@ -0,0 +1,2 @@\nBe kind.\n--- not a header\n',
      },
      {
        path: 'README.md',
        status: 'modified',
        binary: false,
        original: '@@ -1,3 +1,3 @@\n# Title\nold line\ntail\n@@ -10 +10 @@ fn main()\nx\n',
        modified: '@@ -1,3 +1,3 @@\n# Title\nnew line\ntail\n@@ -10 +10 @@ fn main()\ny\n',
      },
      { path: 'new.txt', status: 'renamed', binary: false, original: '', modified: '' },
      {
        path: 'gone.txt',
        status: 'deleted',
        binary: false,
        original: '@@ -1 +0,0 @@\nbye\n',
        modified: '@@ -1 +0,0 @@\n',
      },
      { path: 'logo.png', status: 'modified', binary: true, original: '', modified: '' },
    ]);
  });
});
