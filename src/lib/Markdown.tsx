// Markdown mínimo sem innerHTML: títulos, listas, citações, tabelas simples, blocos de código,
// `código`, **negrito** e links. Links só abrem se forem https, pelo open_url do backend.
import type { ReactNode } from "react";

/** Só https, sem espaço nem usuário no endereço. */
export function safeHttps(url: string): string | null {
  const u = url.trim();
  if (!/^https:\/\/[^\s/@?#]+(?:[/?#]\S*)?$/i.test(u)) return null;
  return u;
}

type Open = (url: string) => void;

function inline(s: string, key: string, open?: Open): ReactNode[] {
  const out: ReactNode[] = [];
  const re = /(`+)([\s\S]*?[^`])\1(?!`)|\*\*([^*]+)\*\*|\[([^\]]+)\]\(([^)\s]+)\)|(https?:\/\/[^\s)<>\]]+[^\s)<>\].,;:!?])/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let i = 0;
  while ((m = re.exec(s))) {
    if (m.index > last) out.push(s.slice(last, m.index));
    const k = `${key}-${i++}`;
    if (m[1]) out.push(<code key={k}>{m[2]}</code>);
    else if (m[3] !== undefined) out.push(<b key={k}>{inline(m[3], k, open)}</b>);
    else {
      const label = m[4] ?? m[6];
      const href = safeHttps(m[5] ?? m[6]);
      out.push(href && open
        ? <a key={k} href={href} className="md-a" onClick={(e) => { e.preventDefault(); open(href); }}>{m[4] ? inline(label, k, open) : label}</a>
        : <span key={k}>{label}</span>);
    }
    last = m.index + m[0].length;
  }
  if (last < s.length) out.push(s.slice(last));
  return out;
}

export function Markdown({ text, onOpen }: { text: string; onOpen?: Open }) {
  const blocks: ReactNode[] = [];
  let list = null as { ordered: boolean; items: string[] } | null;
  let quote: string[] = [];
  let table: string[][] = [];
  const flush = (k: number) => {
    if (list) {
      const items = list.items.map((x, i) => <li key={i}>{inline(x, `l${k}-${i}`, onOpen)}</li>);
      blocks.push(list.ordered ? <ol key={`l${k}`} className="list">{items}</ol> : <ul key={`l${k}`} className="list">{items}</ul>);
      list = null;
    }
    if (quote.length) {
      blocks.push(<blockquote key={`q${k}`} className="md-q"><Markdown text={quote.join("\n")} onOpen={onOpen} /></blockquote>);
      quote = [];
    }
    if (table.length) {
      blocks.push(
        <div key={`t${k}`} className="md-tw"><table className="md-t"><tbody>
          {table.map((row, r) => <tr key={r}>{row.map((c, ci) => (r === 0 ? <th key={ci}>{inline(c, `t${k}-${r}-${ci}`, onOpen)}</th> : <td key={ci}>{inline(c, `t${k}-${r}-${ci}`, onOpen)}</td>))}</tr>)}
        </tbody></table></div>,
      );
      table = [];
    }
  };
  const lines = text.split(/\r?\n/);
  for (let k = 0; k < lines.length; k++) {
    const line = lines[k].trimEnd();
    const fence = /^\s*(```|~~~)/.exec(line);
    if (fence) {
      flush(k);
      const body: string[] = [];
      let j = k + 1;
      while (j < lines.length && !lines[j].trimStart().startsWith(fence[1])) body.push(lines[j++]);
      blocks.push(<pre key={`c${k}`} className="md-pre"><code>{body.join("\n")}</code></pre>);
      k = j;
      continue;
    }
    const q = /^\s*>\s?(.*)$/.exec(line);
    if (q) { if (list || table.length) flush(k); quote.push(q[1]); continue; }
    if (/^\s*\|.*\|\s*$/.test(line)) {
      if (list || quote.length) flush(k);
      if (!/^\s*\|[\s:|-]+\|\s*$/.test(line)) table.push(line.trim().slice(1, -1).split("|").map((c) => c.trim()));
      continue;
    }
    const li = /^\s*[-*+]\s+(.*)$/.exec(line);
    const ol = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    if (li || ol) {
      const ordered = !!ol;
      if (quote.length || table.length || (list && list.ordered !== ordered)) flush(k);
      if (!list) list = { ordered, items: [] };
      list.items.push((li ?? ol)![1]);
      continue;
    }
    flush(k);
    const h = /^(#{1,6})\s+(.*)$/.exec(line);
    if (h) blocks.push(<h4 key={k} className="md-h">{inline(h[2], `h${k}`, onOpen)}</h4>);
    else if (line.trim()) blocks.push(<p key={k} className="md-p">{inline(line, `p${k}`, onOpen)}</p>);
  }
  flush(-1);
  return <div className="md">{blocks}</div>;
}
