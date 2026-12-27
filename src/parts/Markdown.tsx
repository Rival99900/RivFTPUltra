import type { ReactNode } from 'react';
import { openOutside } from '../lib/actions';
import { blocksOf, type Block } from '../lib/markdown';

const inline =
  /(`+)(.+?)\1|\*\*(.+?)\*\*|__(.+?)__|\*([^*\s][^*]*)\*|_([^_\s][^_]*)_(?!\w)|~~(.+?)~~|<kbd>(.*?)<\/kbd>|!\[([^\]]*)\]\([^)]*\)|\[([^\]]+)\]\((https?:\/\/[^)\s]+)[^)]*\)|(https?:\/\/[^\s<>)]+[^\s<>).,])/;

/** The words of a line. Nothing is ever read as HTML: a release cannot bring code into the app. */
export function words(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let rest = text;
  while (rest) {
    const hit = inline.exec(rest);
    if (!hit) break;
    if (hit.index > 0) out.push(rest.slice(0, hit.index));
    const [all, , code, bold, bold2, soft, soft2, gone, key, alt, label, link, bare] = hit;
    const at = out.length;
    if (code !== undefined) out.push(<code key={at}>{code.trim()}</code>);
    else if (bold ?? bold2) out.push(<strong key={at}>{words(bold ?? bold2)}</strong>);
    else if (soft ?? soft2) out.push(<em key={at}>{words(soft ?? soft2)}</em>);
    else if (gone) out.push(<s key={at}>{words(gone)}</s>);
    else if (key !== undefined) out.push(<kbd key={at}>{key}</kbd>);
    else if (alt !== undefined) out.push(alt);
    else {
      const url = link ?? bare;
      out.push(
        <a
          key={at}
          href={url}
          onClick={(event) => {
            event.preventDefault();
            void openOutside({ url });
          }}
        >
          {label ? words(label) : bare}
        </a>,
      );
    }
    rest = rest.slice(hit.index + all.length);
  }
  if (rest) out.push(rest);
  // Other tags are only taken away.
  return out.map((part) => (typeof part === 'string' ? part.replace(/<\/?[a-z][^>]*>/gi, '') : part));
}

function View({ block }: { block: Block }): ReactNode {
  switch (block.kind) {
    case 'title': {
      const Tag = block.level <= 2 ? 'h3' : 'h4';
      return <Tag>{words(block.text)}</Tag>;
    }
    case 'code':
      return <pre>{block.text}</pre>;
    case 'line':
      return <hr />;
    case 'quote':
      return (
        <blockquote>
          {block.blocks.map((item, index) => (
            <View block={item} key={index} />
          ))}
        </blockquote>
      );
    case 'list': {
      const Tag = block.ordered ? 'ol' : 'ul';
      return (
        <Tag>
          {block.items.map(({ text, done, blocks }, index) => (
            <li key={index} className={done === undefined ? undefined : done ? 'done' : 'todo'}>
              {words(text)}
              {blocks.map((item, inner) => (
                <View block={item} key={inner} />
              ))}
            </li>
          ))}
        </Tag>
      );
    }
    case 'table':
      return (
        <div className="table">
          <table>
            <thead>
              <tr>
                {block.head.map((cell, index) => (
                  <th key={index}>{words(cell)}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, index) => (
                <tr key={index}>
                  {row.map((cell, inner) => (
                    <td key={inner}>{words(cell)}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    default:
      return <p>{words(block.text)}</p>;
  }
}

export const Markdown = ({ text }: { text: string }) => (
  <div className="markdown">
    {blocksOf(text).map((block, index) => (
      <View block={block} key={index} />
    ))}
  </div>
);
