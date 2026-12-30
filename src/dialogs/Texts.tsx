import { useEffect, useMemo, useState } from 'react';
import { exactAnswer, explain, useText } from '../i18n';
import { asEngineError, call } from '../lib/engine';
import { compareLines, fold } from '../lib/lines';
import { useStore, type TextSide } from '../lib/store';
import type { EngineError, FileContent } from '../lib/types';
import { Modal } from './Modal';

/** Rows drawn at most: beyond, nobody reads them, and the window would slow down. */
const SHOWN = 3000;

/** Two versions of a text, with what one has and the other has not. */
export function Texts({ before, after }: { before: TextSide; after: TextSide }) {
  const t = useText();
  const lang = useStore((state) => state.settings.lang);
  const [texts, setTexts] = useState<[string, string] | null>(null);
  const [error, setError] = useState<EngineError | null>(null);
  const [all, setAll] = useState(false);

  useEffect(() => {
    const read = async ({ session, path }: TextSide) => {
      const { text } = await call<FileContent>('file.read', { session, path });
      if (text === undefined) throw { code: 'not_text', message: path };
      return text;
    };
    Promise.all([read(before), read(after)]).then(setTexts, (problem) => setError(asEngineError(problem)));
  }, [before, after]);

  const lines = useMemo(() => texts && compareLines(...texts), [texts]);
  const rows = useMemo(() => lines && (all ? lines : fold(lines)), [lines, all]);
  const count = (kind: 'gone' | 'new') => lines?.filter((line) => line.kind === kind).length ?? 0;
  const [gone, fresh] = [count('gone'), count('new')];
  const same = lines !== null && gone + fresh === 0;
  const problem = error && explain(lang, error.code);

  return (
    <Modal title={t('texts')} size="sheet">
      <div className="sides">
        <span className="gone">
          <b>{before.place}</b>
          <span className="cut" title={before.path}>
            {before.path}
          </span>
        </span>
        <span className="new">
          <b>{after.place}</b>
          <span className="cut" title={after.path}>
            {after.path}
          </span>
        </span>
      </div>
      {error && problem && (
        <div className="empty">
          <strong>{problem.title}</strong>
          <p>{problem.help}</p>
          <code>{exactAnswer(lang, error.message)}</code>
        </div>
      )}
      {!lines && !error && <progress aria-label={t('texts')} />}
      {same && (
        <div className="empty">
          <strong>{t('textsSame')}</strong>
          {texts && texts[0] !== texts[1] && <p>{t('textsEnds')}</p>}
        </div>
      )}
      {rows && !same && (
        <div className="lines" tabIndex={0} role="region" aria-label={t('texts')}>
          {rows.slice(0, SHOWN).map((row, index) =>
            'hidden' in row ? (
              <button type="button" className="folded" key={index} onClick={() => setAll(true)}>
                {t('textsFolded', { count: row.hidden })}
              </button>
            ) : (
              <div className={row.kind} key={index}>
                <i>{row.before}</i>
                <i>{row.after}</i>
                <b aria-label={row.kind === 'same' ? undefined : t(`line_${row.kind}`)}>
                  {{ same: '', gone: '−', new: '+' }[row.kind]}
                </b>
                <code>{row.text || ' '}</code>
              </div>
            ),
          )}
        </div>
      )}
      {lines && !same && (
        <footer>
          <span className="hint space">
            {t('textsCount', { gone, fresh })}
            {rows && rows.length > SHOWN && `. ${t('textsLong', { count: SHOWN })}`}
          </span>
          <button type="button" className="soft" aria-pressed={all} onClick={() => setAll(!all)}>
            {t(all ? 'textsOnly' : 'textsAll')}
          </button>
        </footer>
      )}
    </Modal>
  );
}
