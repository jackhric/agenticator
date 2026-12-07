export interface FilePatch {
  path: string;
  status: 'added' | 'deleted' | 'modified' | 'renamed';
  binary: boolean;
  original: string;
  modified: string;
}

interface Draft extends Omit<FilePatch, 'original' | 'modified'> {
  original: string[];
  modified: string[];
}

const fileHeader = /^diff --git a\/(.*) b\/(.*)$/;
const hunkHeader = /^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/;

function join(lines: string[]): string {
  return lines.length === 0 ? '' : `${lines.join('\n')}\n`;
}

function finish(draft: Draft): FilePatch {
  return { ...draft, original: join(draft.original), modified: join(draft.modified) };
}

/**
 * Splits `git diff` output into files. Each side holds only the lines the
 * hunks carry, so a viewer shows git's own hunks instead of diffing whole files.
 */
export function parsePatch(patch: string): FilePatch[] {
  const files: FilePatch[] = [];
  let draft: Draft | null = null;
  let oldLeft = 0;
  let newLeft = 0;

  for (const line of patch.split('\n')) {
    if (draft !== null && (oldLeft > 0 || newLeft > 0)) {
      const body = line.slice(1);
      if (line.startsWith('+')) {
        draft.modified.push(body);
        newLeft -= 1;
      } else if (line.startsWith('-')) {
        draft.original.push(body);
        oldLeft -= 1;
      } else if (!line.startsWith('\\')) {
        draft.original.push(body);
        draft.modified.push(body);
        oldLeft -= 1;
        newLeft -= 1;
      }
      continue;
    }

    const file = fileHeader.exec(line);
    if (file !== null) {
      if (draft !== null) files.push(finish(draft));
      draft = {
        path: file[2] ?? '',
        status: 'modified',
        binary: false,
        original: [],
        modified: [],
      };
      continue;
    }
    if (draft === null) continue;

    const hunk = hunkHeader.exec(line);
    if (hunk !== null) {
      oldLeft = Number(hunk[1] ?? 1);
      newLeft = Number(hunk[2] ?? 1);
      draft.original.push(line);
      draft.modified.push(line);
    } else if (line.startsWith('new file mode')) {
      draft.status = 'added';
    } else if (line.startsWith('deleted file mode')) {
      draft.status = 'deleted';
    } else if (line.startsWith('rename to ')) {
      draft.status = 'renamed';
    } else if (line.startsWith('Binary files ') || line === 'GIT binary patch') {
      draft.binary = true;
    }
  }
  if (draft !== null) files.push(finish(draft));
  return files;
}
