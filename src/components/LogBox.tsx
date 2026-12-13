import { useEffect, useMemo, useRef, type ReactNode } from "react";

/** Nível de uma linha: do tracing do LARP ("2026-...Z  WARN alvo: ...") ou das saídas do kit ("ERRO ...", "AVISO ..."). */
type Level = "error" | "warn" | "info" | "debug" | "trace" | "ok" | null;

// tracing do LARP: horário, nível, alvo opcional ("larp_gpu::host:"), mensagem
const TRACING = /^(\d{4}-\d{2}-\d{2}T[\d:.]+Z?)(\s+)(TRACE|DEBUG|INFO|WARN|ERROR)(\s+)((?:[A-Za-z_][\w]*::)*[A-Za-z_][\w]*:)?(.*)$/;
// saídas do kit e do launcher (PT e EN), sem horário
const PLAIN: [RegExp, Level][] = [
  [/^\s*(?:\[?(?:ERRO|ERROR|FALHA|FAIL(?:ED)?|FATAL)\]?\b|.*\b(?:REPROVADO|panicked at)\b)/i, "error"],
  [/^\s*(?:\[?(?:AVISO|WARN(?:ING)?|ATEN[CÇ][AÃ]O)\]?\b)/i, "warn"],
  [/^\s*(?:\[?(?:OK|PASS(?:ED)?|SUCESSO)\]?\b)/, "ok"],
];
const LEVEL: Record<string, Level> = { ERROR: "error", WARN: "warn", INFO: "info", DEBUG: "debug", TRACE: "trace" };

function line(s: string, i: number): ReactNode {
  const m = TRACING.exec(s);
  if (m) {
    const lv = LEVEL[m[3]];
    return (
      <span key={i} className={`lg-line lg-${lv}`}>
        <span className="lg-ts">{m[1]}</span>{m[2]}<span className="lg-lv">{m[3]}</span>{m[4]}
        {m[5] && <span className="lg-tg">{m[5]}</span>}
        <span className="lg-msg">{m[6]}</span>{"\n"}
      </span>
    );
  }
  const hit = PLAIN.find(([re]) => re.test(s));
  return <span key={i} className={hit ? `lg-line lg-${hit[1]}` : "lg-line"}>{s}{"\n"}</span>;
}

export function LogBox({ text, empty, height, follow = true, label, className }: {
  text: string; empty: string; height?: number; follow?: boolean; label: string; className?: string;
}) {
  const ref = useRef<HTMLPreElement>(null);
  useEffect(() => {
    if (follow && ref.current) ref.current.scrollTop = ref.current.scrollHeight;
  }, [text, follow]);
  // cor por nível; o texto copiado continua igual ao do arquivo
  const body = useMemo(() => (text ? text.replace(/\r/g, "").replace(/\n$/, "").split("\n").map(line) : empty), [text, empty]);
  return (
    <pre className={`logbox${className ? ` ${className}` : ""}`} ref={ref} style={height ? { height } : undefined} tabIndex={0} aria-label={label}>
      {body}
    </pre>
  );
}
