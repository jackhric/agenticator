import { useEffect, useMemo, useRef } from 'react';
import { unifiedMergeView } from '@codemirror/merge';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { parsePatch, type FilePatch } from '../lib/patch.ts';
import { styleNonce } from '../lib/style-nonce.ts';
import { Badge } from './badge.tsx';

const theme = EditorView.theme({
  '&': {
    color: 'var(--color-foreground)',
    backgroundColor: 'var(--color-surface)',
    fontSize: 'var(--text-xs)',
  },
  '.cm-scroller': { fontFamily: 'var(--font-mono)' },
  '.cm-gutters': {
    backgroundColor: 'var(--color-raised)',
    color: 'var(--color-muted)',
    borderRight: '1px solid var(--color-border)',
  },
  '&.cm-focused': { outline: 'none' },
});

function FileDiff({ file }: { file: FilePatch }) {
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const parent = host.current;
    if (parent === null) return () => {};
    const nonce = styleNonce();
    const view = new EditorView({
      parent,
      doc: file.modified,
      extensions: [
        ...(nonce === undefined ? [] : [EditorView.cspNonce.of(nonce)]),
        EditorView.editable.of(false),
        EditorState.readOnly.of(true),
        theme,
        unifiedMergeView({ original: file.original, mergeControls: false }),
      ],
    });
    return () => {
      view.destroy();
    };
  }, [file.original, file.modified]);

  return <div ref={host} />;
}

const statusTone = {
  added: 'success',
  deleted: 'danger',
  modified: 'neutral',
  renamed: 'accent',
} as const;

export interface DiffViewProps {
  /** `git diff` output. */
  patch: string;
}

export function DiffView({ patch }: DiffViewProps) {
  const files = useMemo(() => parsePatch(patch), [patch]);
  if (files.length === 0) {
    return (
      <p data-slot="diff-view" className="text-sm text-muted">
        No changes.
      </p>
    );
  }
  return (
    <div data-slot="diff-view" className="flex flex-col gap-md">
      {files.map((file) => (
        <section
          key={file.path}
          aria-label={file.path}
          className="overflow-hidden rounded-md border bg-surface"
        >
          <header className="flex items-center justify-between gap-sm border-b bg-raised px-sm py-xs">
            <h3 className="font-mono text-sm text-foreground">{file.path}</h3>
            <Badge tone={statusTone[file.status]}>{file.status}</Badge>
          </header>
          {file.binary ? (
            <p className="p-sm text-sm text-muted">Binary file.</p>
          ) : file.original === '' && file.modified === '' ? (
            <p className="p-sm text-sm text-muted">No content changes.</p>
          ) : (
            <FileDiff file={file} />
          )}
        </section>
      ))}
    </div>
  );
}
