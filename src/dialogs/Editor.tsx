import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json } from '@codemirror/lang-json';
import { markdown } from '@codemirror/lang-markdown';
import { php } from '@codemirror/lang-php';
import { python } from '@codemirror/lang-python';
import { xml } from '@codemirror/lang-xml';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { EditorView, keymap } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import { basicSetup } from 'codemirror';
import { Fragment, useEffect, useRef, useState } from 'react';
import { exactAnswer, explain, useText } from '../i18n';
import { complain, load, toast } from '../lib/actions';
import { asEngineError, call } from '../lib/engine';
import { formatDate, formatSize } from '../lib/format';
import { closeDialog, openDialog, useStore, type Target } from '../lib/store';
import type { EngineError, Entry, FileContent, Version } from '../lib/types';
import { Modal } from './Modal';

const colors = HighlightStyle.define([
  { tag: [tags.keyword, tags.tagName, tags.operatorKeyword], color: 'var(--code-word)' },
  { tag: [tags.string, tags.attributeValue], color: 'var(--code-text)' },
  { tag: [tags.comment, tags.meta], color: 'var(--ink-2)' },
  { tag: [tags.number, tags.bool, tags.atom, tags.unit], color: 'var(--code-number)' },
  { tag: [tags.propertyName, tags.attributeName], color: 'var(--code-name)' },
]);

function languageOf(name: string) {
  const ext = name.toLowerCase().split('.').pop() ?? '';
  if (['html', 'htm', 'vue'].includes(ext)) return html();
  if (['css', 'scss'].includes(ext)) return css();
  if (['js', 'mjs', 'cjs', 'jsx', 'ts', 'tsx'].includes(ext))
    return javascript({ jsx: true, typescript: ext.startsWith('ts') });
  if (ext === 'json') return json();
  if (['php', 'phtml'].includes(ext)) return php();
  if (['xml', 'svg'].includes(ext)) return xml();
  if (['md', 'markdown'].includes(ext)) return markdown();
  if (ext === 'py') return python();
  return [];
}

const pictures: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  webp: 'image/webp',
  avif: 'image/avif',
  ico: 'image/x-icon',
  bmp: 'image/bmp',
};

const played: Record<string, string> = {
  mp4: 'video/mp4',
  m4v: 'video/mp4',
  webm: 'video/webm',
  mov: 'video/quicktime',
  mp3: 'audio/mpeg',
  m4a: 'audio/mp4',
  ogg: 'audio/ogg',
  wav: 'audio/wav',
  flac: 'audio/flac',
};

export default function Editor({ target }: { target: Target }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const [file, setFile] = useState<FileContent | null>(null);
  const [error, setError] = useState<EngineError | null>(null);
  const [changed, setChanged] = useState(false);
  const [busy, setBusy] = useState(false);
  const [versions, setVersions] = useState<Version[]>([]);
  const box = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const known = useRef<Entry | null>(null);
  const session = target.side === 'remote' ? target.tab : null;
  const { name } = target.entry;

  const end = name.toLowerCase().split('.').pop() ?? '';
  const play = played[end];

  useEffect(() => {
    call<FileContent>('file.read', { session, path: target.path, play: Boolean(play) }).then(
      (content) => {
        known.current = content.entry;
        setFile(content);
      },
      (problem) => setError(asEngineError(problem)),
    );
  }, [session, target.path, play]);

  const listVersions = () => {
    if (session) call<Version[]>('file.versions', { session, path: target.path }).then(setVersions, () => {});
  };
  useEffect(listVersions, [session, target.path]);

  /** Puts an older version in the editor. Nothing changes on the server until it is saved. */
  const bringBack = (version: string) => {
    call<FileContent>('file.read', { session: version ? null : session, path: version || target.path }).then(
      ({ text }) => {
        const editor = view.current;
        if (editor && text !== undefined)
          editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: text } });
      },
      complain,
    );
  };

  const save = async (force = false) => {
    if (!file || !view.current) return;
    setBusy(true);
    try {
      const { entry } = await call<{ entry: Entry }>('file.write', {
        session,
        path: target.path,
        text: view.current.state.doc.toString(),
        encoding: file.encoding,
        crlf: file.crlf,
        expected: known.current,
        force,
      });
      known.current = entry;
      setChanged(false);
      toast('good', t(session ? 'saved' : 'savedLocal'));
      void load(target.tab, target.side);
      listVersions();
    } catch (problem) {
      if (asEngineError(problem).code === 'changed_on_server')
        openDialog({
          kind: 'confirm',
          title: t('changedTitle2'),
          help: t('changedHelp2'),
          confirm: t('overwrite'),
          danger: true,
          done: () => void save(true),
        });
      else complain(problem);
    }
    setBusy(false);
  };
  const latestSave = useRef(save);
  latestSave.current = save;

  useEffect(() => {
    if (file?.text === undefined || !box.current) return;
    const editor = new EditorView({
      parent: box.current,
      doc: file.text,
      extensions: [
        keymap.of([{ key: 'Mod-s', run: () => (void latestSave.current(), true) }]),
        basicSetup,
        languageOf(name),
        syntaxHighlighting(colors),
        EditorView.updateListener.of((update) => update.docChanged && setChanged(true)),
      ],
    });
    view.current = editor;
    editor.focus();
    return () => editor.destroy();
  }, [file, name]);

  const leave = () => {
    if (!changed) return closeDialog();
    openDialog({
      kind: 'confirm',
      title: t('unsaved'),
      help: t('unsavedHelp', { name }),
      confirm: t('discard'),
      danger: true,
      done: closeDialog,
    });
  };

  const picture = pictures[end];
  const problem = error && explain(lang, error.code);
  return (
    <Modal title={name} size="sheet" onClose={leave}>
      <div className="editor">
        {error && problem && (
          <div className="empty">
            <strong>{problem.title}</strong>
            <p>{problem.help}</p>
            <code>{exactAnswer(lang, error.message)}</code>
          </div>
        )}
        {file?.text !== undefined && <div className="code" ref={box} />}
        {file?.fields && (
          <dl className="facts fields-table">
            {file.fields.map(([key, value]) => (
              <Fragment key={key}>
                <dt>{key}</dt>
                <dd>{value}</dd>
              </Fragment>
            ))}
          </dl>
        )}
        {file?.base64 !== undefined &&
          !file.fields &&
          (play ? (
            <Player type={play} base64={file.base64} name={name} />
          ) : picture ? (
            <div className="picture">
              <img src={`data:${picture};base64,${file.base64}`} alt={name} />
            </div>
          ) : (
            <div className="binary">
              <p>{t('binary')}</p>
              <pre>{hex(file.base64)}</pre>
            </div>
          ))}
      </div>
      <footer>
        <span className="where cut">{target.path}</span>
        {file && (
          <span className="hint">
            {formatSize(file.size, lang)}
            {file.encoding ? `, ${file.encoding.toUpperCase()}` : ''}
          </span>
        )}
        {versions.length > 0 && file?.text !== undefined && (
          <select
            className="versions"
            aria-label={t('versions')}
            title={t('versions')}
            defaultValue=""
            onChange={(event) => bringBack(event.target.value)}
          >
            <option value="">{t('versionNow')}</option>
            {versions.map((version) => (
              <option key={version.path} value={version.path}>
                {formatDate(version.at, lang)}, {formatSize(version.size, lang)}
              </option>
            ))}
          </select>
        )}
        <button type="button" className="soft" onClick={leave}>
          {t('close')}
        </button>
        {file?.text !== undefined && (
          <button type="button" className="main" disabled={!changed || busy} onClick={() => void save()}>
            {t('saveFile')}
          </button>
        )}
      </footer>
    </Modal>
  );
}

/** A sound or a video, with the buttons of the system. */
function Player({ type, base64, name }: { type: string; base64: string; name: string }) {
  const t = useText();
  const [url, setUrl] = useState('');
  const [bad, setBad] = useState(false);
  useEffect(() => {
    const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0));
    const made = URL.createObjectURL(new Blob([bytes], { type }));
    setUrl(made);
    return () => URL.revokeObjectURL(made);
  }, [base64, type]);
  const Tag = type.startsWith('video') ? 'video' : 'audio';
  return (
    <div className="picture">
      {bad ? (
        <p>{t('cannotPlay')}</p>
      ) : (
        url && <Tag src={url} controls aria-label={name} onError={() => setBad(true)} />
      )}
    </div>
  );
}

function hex(base64: string): string {
  const bytes = atob(base64.slice(0, 5464));
  const lines: string[] = [];
  for (let at = 0; at < bytes.length; at += 16) {
    const part = [...bytes.slice(at, at + 16)];
    const codes = part.map((char) => char.charCodeAt(0).toString(16).padStart(2, '0')).join(' ');
    const text = part.map((char) => (/[ -~]/.test(char) ? char : '.')).join('');
    lines.push(`${at.toString(16).padStart(6, '0')}  ${codes.padEnd(47)}  ${text}`);
  }
  return lines.join('\n');
}
