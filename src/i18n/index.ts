import { useStore } from '../lib/store';
import { en, type Key } from './en';
import { fr } from './fr';

export type Lang = 'en' | 'fr';
export type Translate = (key: Key, values?: Record<string, string | number>) => string;

const texts = { en, fr };

export function translate(lang: Lang, key: Key, values: Record<string, string | number> = {}): string {
  // `1 file | {count} files`: the first form is for one.
  const [one, many] = texts[lang][key].split(' | ');
  const text = many && values.count !== 1 ? many : one;
  return glue(lang, text).replace(/\{(\w+)\}/g, (whole, name) => String(values[name] ?? whole));
}

/** In French, a space comes before some signs. It must not let them start a line alone. */
const glue = (lang: Lang, text: string) =>
  lang === 'fr' ? text.replace(/ (?=[?!:;»])|(?<=«) /g, '\u00a0') : text;

export function useText(): Translate {
  const lang = useStore((state) => state.settings.lang);
  return (key, values) => translate(lang, key, values);
}

/** The sentence and the advice for an error code, with a general one for unknown codes. */
export function explain(lang: Lang, code: string): { title: string; help: string } {
  const key = `err_${code}` in en ? code : 'system';
  return {
    title: translate(lang, `err_${key}` as Key),
    help: translate(lang, `err_${key}_help` as Key),
  };
}

/** What the system answered, in the language of the app. The words of a server stay as they are. */
export function exactAnswer(lang: Lang, text: string): string {
  return text.replace(/(\w+) \(os error (-?\d+)\)/g, (_, kind: string, number: string) => {
    const key = `io_${kind}` in en ? `io_${kind}` : 'io_Other';
    return translate(lang, 'systemCode', { text: translate(lang, key as Key), number });
  });
}
