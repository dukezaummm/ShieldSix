import assert from "node:assert/strict";
import test from "node:test";
import { blockOf } from "../src/lib/tech.ts";

// Perfis 5 (DLSS + XeSS-FG) e 6 (Intel pelo unlocker): XeSS-FG pelo MFG Unlocker externo.
const p5 = { id: "5-xess-fg", requires: ["nvidia_rtx", "dlss", "mfg_unlocker", "streamline", "xemfg_unlocker", "xess_runtime", "hags"], blocked_reason: "x", tech: { frame_generator: "dlss" } };
const p6 = { id: "6-xess-sr", requires: ["nvidia_rtx", "xess_sr", "mfg_unlocker", "streamline", "xemfg_unlocker", "xess_runtime", "hags", "dp4a"], blocked_reason: "x", tech: { frame_generator: "dlss" } };
const base = { nvidia_rtx: true, dlss: true, streamline: true, hags: true, dp4a: true, xess_sr: true, xess_sr_exe: true, xefg_exe: true };

test("RTX 40/50 sem o MFG Unlocker externo: Baixar pede o pacote mfg (XeMFG) junto do xess", () => {
  // o desbloqueio embutido das RTX 40/50 conta como mfg_unlocker, mas nao tem XeMFG
  const k = { dist: true, capabilities: { ...base, rtx40plus: true, mfg_unlocker: true, xemfg_unlocker: false, xess_runtime: false } };
  for (const p of [p5, p6]) {
    const b = blockOf(p, k);
    assert.equal(b.kind, "runtime");
    assert.deepEqual([...b.pkgs].sort(), ["mfg", "xess"]);
  }
});

test("RTX 20/30 sem unlocker: mfg uma vez so", () => {
  const k = { dist: true, capabilities: { ...base, rtx40plus: false, mfg_unlocker: false, xemfg_unlocker: false, xess_runtime: false } };
  assert.deepEqual([...blockOf(p5, k).pkgs].sort(), ["mfg", "xess"]);
});

test("unlocker presente, falta so a dupla da Intel: so o xess", () => {
  const k = { dist: true, capabilities: { ...base, rtx40plus: true, mfg_unlocker: true, xemfg_unlocker: true, xess_runtime: false } };
  assert.deepEqual(blockOf(p5, k).pkgs, ["xess"]);
});

test("RTX 40/50 sem nada faltando de unlocker: o embutido continua sem pedir mfg para o perfil 2", () => {
  const p2 = { id: "2-dlss-fg", requires: ["nvidia_rtx", "dlss", "mfg_unlocker", "streamline"], blocked_reason: "x", tech: { frame_generator: "dlss" } };
  const k = { dist: true, capabilities: { ...base, rtx40plus: true, mfg_unlocker: false, streamline: false } };
  assert.deepEqual(blockOf(p2, k).pkgs, ["streamline"]);
});
