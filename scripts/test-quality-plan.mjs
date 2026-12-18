import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { INT8_PLAN, PERF, PERF_KEYS, fgMults, fgPlan, fgTechOf, fgTechs, isRtx2030, rtx40Plus } from "../src/lib/qualityPlan.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const ui = JSON.parse(readFileSync(join(root, "src-tauri", "data", "larp-opcoes-ui.json"), "utf8"));
const byId = new Map(ui.options.map((o) => [o.id, o]));

/** O valor cabe na regra da opcao: um da lista, ou um numero dentro de min e max. */
function fits(o, v) {
  const r = o.rule ?? {};
  if (Array.isArray(r.values) && r.values.length) return r.values.includes(v);
  if (r.num) {
    const n = Number(v);
    return Number.isFinite(n) && (r.min == null || n >= r.min) && (r.max == null || n <= r.max);
  }
  return false;
}

function checkPlan(name, plan) {
  const ids = Object.keys(plan);
  assert.ok(ids.length > 0, name);
  for (const id of ids) {
    const o = byId.get(id);
    assert.ok(o, `${name}: ${id} nao existe no catalogo`);
    assert.equal(o.access, "write", `${name}: ${id} nao e gravavel`);
    const v = plan[id];
    // null: o "Padrao" tira a chave (volta o padrao do jogo)
    if (v !== null) assert.ok(fits(o, v), `${name}: ${id}=${v} fora da regra ${JSON.stringify(o.rule)}`);
  }
}

test("os perfis de desempenho so usam chaves e valores do catalogo", () => {
  assert.deepEqual(PERF_KEYS, ["stock", "console", "maxfps"]);
  for (const k of PERF_KEYS) checkPlan(`PERF.${k}`, PERF[k]);
  // os tres perfis sao a mesma lista de chaves; o Padrao tira todas
  const keys = (p) => Object.keys(p).sort().join(",");
  assert.equal(keys(PERF.console), keys(PERF.stock));
  assert.equal(keys(PERF.maxfps), keys(PERF.stock));
  assert.ok(Object.values(PERF.stock).every((v) => v === null));
});

test("o atalho INT8 so usa chaves e valores do catalogo", () => {
  checkPlan("INT8_PLAN", INT8_PLAN);
  assert.equal(INT8_PLAN["env:LARP_DLSS_INT8_FG"], "1");
  assert.equal(INT8_PLAN["settings:frame_generator"], "dlss");
});

test("isRtx2030 so aceita GeForce RTX das series 20 e 30", () => {
  for (const n of ["NVIDIA GeForce RTX 2060 SUPER", "NVIDIA GeForce RTX 3050 Ti Laptop GPU", "RTX 3090", "NVIDIA GeForce RTX 2080 Ti"]) assert.ok(isRtx2030(n), n);
  for (const n of ["NVIDIA GeForce RTX 4070", "NVIDIA GeForce GTX 1660 SUPER", "NVIDIA GeForce RTX 5090", "AMD Radeon RX 7800 XT", "", null, undefined]) assert.ok(!isRtx2030(n), String(n));
});

// A whitelist do duke.ps1 do kit (fora do git): toda variavel de abertura gravavel do catalogo precisa
// estar nela, senao o kit barra o que a tela grava. Pulado quando o kit nao esta nesta maquina.
const kitPaths = [
  process.env.SHIELDSIX_KIT_DUKE,
  join(root, "..", "Larp", "DUKE-LARP-XESS", "Installer", "duke.ps1"),
  join(root, "src-tauri", "target", "release", "game", "DUKE-LARP-XESS", "Installer", "duke.ps1"),
].filter((p) => p && existsSync(p));

test("as variaveis gravaveis do catalogo estao na whitelist do duke.ps1", { skip: kitPaths.length === 0 && "kit nao encontrado" }, () => {
  const envs = ui.options.filter((o) => o.src === "env" && o.access === "write" && o.store === "env").map((o) => o.envName ?? o.key);
  assert.ok(envs.includes("LARP_DLSS_INT8_FG"));
  for (const p of kitPaths) {
    const listed = new Set(readFileSync(p, "utf8").split(/\r?\n/).map((l) => /^(LARP_[A-Z0-9_]+)\|/.exec(l)?.[1]).filter(Boolean));
    const missing = envs.filter((e) => !listed.has(e));
    assert.deepEqual(missing, [], `${p}: fora da whitelist`);
  }
});

test("geracao de quadros: tecnologias por placa", () => {
  const rtx30 = { cls: "rtx", name: "NVIDIA GeForce RTX 3060", unlocker: false, int8: true };
  const t = (g) => Object.fromEntries(fgTechs(g).map((a) => [a.tech, a]));
  assert.equal(t(rtx30).dlss.why, "rtx40");
  assert.equal(t({ ...rtx30, unlocker: true }).dlss.why, null);
  assert.equal(t(rtx30)["dlss-int8"].hidden, false);
  assert.equal(t({ ...rtx30, int8: false })["dlss-int8"].hidden, true);
  const rtx40 = { cls: "rtx", name: "NVIDIA GeForce RTX 4070", unlocker: false, int8: true };
  assert.equal(t(rtx40).dlss.why, null);
  assert.equal(t(rtx40)["dlss-int8"].hidden, true);
  const amd = { cls: "amd", name: "AMD Radeon RX 6700 XT", unlocker: false, int8: true };
  assert.equal(t(amd).dlss.why, "rtx");
  assert.equal(t(amd)["dlss-int8"].hidden, true);
  assert.equal(t(amd).fsr.why, null);
  assert.equal(t(amd).xess.why, null);
  assert.ok(rtx40Plus("RTX 5090") && !rtx40Plus("RTX 3090") && !rtx40Plus("GTX 1080"));
});

test("geracao de quadros: multiplicador por tecnologia", () => {
  const g = { cls: "rtx", name: "RTX 4070", unlocker: false, int8: false };
  assert.deepEqual(fgMults("fsr", g).ok, ["2x"]);
  assert.deepEqual(fgMults("xess", g).ok, ["2x"]);
  assert.deepEqual(fgMults("xess", { ...g, cls: "intel_arc" }).ok, ["2x", "3x", "4x"]);
  assert.deepEqual(fgMults("dlss", g).ok, ["2x", "3x", "4x"]);
  assert.deepEqual(fgMults("dlss", { ...g, unlocker: true }).all, ["2x", "3x", "4x", "5x", "6x"]);
  assert.deepEqual(fgMults("off", g).all, []);
  // o pacote DLSS INT8 gera so 2x
  assert.deepEqual(fgMults("dlss-int8", { ...g, name: "RTX 3060", int8: true }), { all: ["2x"], ok: ["2x"] });
});

test("geracao de quadros: tecnologia lida e lote igual ao do backend", () => {
  const vals = (o) => (id) => o[id] ?? null;
  assert.equal(fgTechOf(vals({})), "off");
  assert.equal(fgTechOf(vals({ "settings:frame_generation": "2x", "settings:frame_generator": "xess" })), "xess");
  assert.equal(fgTechOf(vals({ "settings:frame_generation": "3x", "settings:frame_generator": "dlss", "env:LARP_DLSS_INT8_FG": "1" })), "dlss-int8");
  assert.equal(fgTechOf(vals({ "settings:frame_generation": "2x", "settings:frame_generator": "mvfg" })), "other");
  // sem gerador escolhido: DLSS so onde ele gera (RTX 40+, ou RTX 20/30 com o desbloqueio), senao FSR
  const gen2x = vals({ "settings:frame_generation": "2x" });
  assert.equal(fgTechOf(gen2x, { cls: "rtx", name: "RTX 4070", unlocker: false, int8: false }), "dlss");
  assert.equal(fgTechOf(gen2x, { cls: "rtx", name: "RTX 3060", unlocker: false, int8: false }), "fsr");
  assert.equal(fgTechOf(gen2x, { cls: "rtx", name: "RTX 3060", unlocker: true, int8: false }), "dlss");
  assert.equal(fgTechOf(gen2x, { cls: "amd", name: "RX 7800 XT", unlocker: false, int8: false }), "fsr");
  assert.equal(fgPlan("dlss-int8", "4x", vals({}))["settings:frame_generation"], "2x");
  assert.deepEqual(fgPlan("off", "3x", vals({})), { "settings:frame_generation": "off" });
  assert.deepEqual(fgPlan("fsr", "4x", vals({})), { "settings:frame_generator": "fsr", "settings:frame_generation": "2x" });
  assert.deepEqual(fgPlan("xess", "6x", vals({ "env:LARP_DLSS_INT8_FG": "1" })),
    { "settings:frame_generator": "xess", "settings:frame_generation": "4x", "env:LARP_DLSS_INT8_FG": null });
  const i8 = fgPlan("dlss-int8", "2x", vals({ "settings:reflex": "off" }));
  assert.deepEqual(i8, { "settings:frame_generator": "dlss", "settings:frame_generation": "2x", "env:LARP_DLSS_INT8": "auto-int8", "env:LARP_DLSS_INT8_FG": "1", "settings:reflex": "on" });
  // cada valor do lote cabe no catalogo (null = tirar a escolha)
  for (const [id, v] of Object.entries(i8)) assert.ok(v === null || fits(byId.get(id), v), id);
});
