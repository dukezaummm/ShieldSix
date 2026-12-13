// Mock da aba Componentes: o inventario real desta maquina (LARP v1.3.0 + build nativa C + kit).
// ?mock=comp-missing tira o DLSS-G e a XeLL da build nativa; ?mock=comp-different troca o sl.interposer.
// ?mock=comp-update: o kit validou um XeSS mais novo que o do XeMFG (botao Atualizar) e um DLSS mais novo
// que o da release (sem caminho no kit); ?mock=comp-published: o GitHub tem XeSS 3.1.0 (so aviso).
// Restaurar no mock: o DLSS-G e o sl.interposer voltam de copia local, a XeLL pelo perfil; desfazer volta tudo.
import type {
  CompFile, CompOrigin, CompPackage, CompPackageId, CompPlan, CompPlanItem, CompRelease, CompRestore, CompRestoreReport, CompSource, ComponentsStatus,
} from "./components";

type Row = [path: string, sha: string, version: string, bytes: number];
const RESTORE: Record<CompSource, CompRestore> = { official: "official_release", native: "native_build", kit: "kit_profile", third_party: "none", mod: "mod" };
const origin = (code: CompOrigin["code"], o: Partial<CompOrigin> = {}): CompOrigin =>
  ({ code, release: null, stage: null, folder: null, name: null, version: null, detail: null, ...o });
const OFF = origin("official", { release: "LarpCity v1.3.0 (NVIDIA)" });
const KIT = origin("kit", { detail: "kit XeSS\\, https://github.com/intel/xess v3.0.2, signed by Intel" });

function f([path, sha, version, bytes]: Row, source: CompSource, o: CompOrigin, restore?: CompRestore): CompFile {
  return {
    path, name: path.split("/").pop() ?? path, state: "verified", bytes, sha256: sha, expected_sha256: sha, expected_bytes: bytes, version, expected_version: version,
    source, origin: o, owner: null, owner_id: null, restore: restore ?? RESTORE[source],
  };
}

/** Catalogo validado do kit (DUKE-LARP-XESS\Installer\components-catalog.json), so o que o mock mostra. */
type Cat = { id: string; title: string; repo: string | null; validated: string | null; screen: CompPackageId[]; files: [name: string, label: string | null][] };
const CAT: Cat[] = [
  { id: "xess", title: "XeSS SDK", repo: "intel/xess", validated: "3.0.2", screen: ["xess", "xemfg", "optiscaler"], files: [["libxess.dll", "SR"], ["libxess_fg.dll", "FG"], ["libxell.dll", "XeLL"]] },
  { id: "dlss", title: "DLSS", repo: "NVIDIA/DLSS", validated: "310.9.16", screen: ["dlss", "streamline"], files: [["nvngx_dlss.dll", "SR"], ["nvngx_dlssd.dll", "RR"], ["nvngx_dlssg.dll", "FG"]] },
  { id: "streamline", title: "Streamline SDK", repo: "NVIDIA-RTX/Streamline", validated: "2.14.16", screen: ["streamline"], files: [["sl.interposer.dll", null], ["sl.common.dll", null], ["sl.dlss_g.dll", null], ["sl.pcl.dll", null], ["sl.reflex.dll", null]] },
  { id: "fsr", title: "FidelityFX SDK", repo: "GPUOpen-LibrariesAndSDKs/FidelityFX-SDK", validated: null, screen: ["fsr"], files: [["amd_fidelityfx_upscaler_dx12.dll", "FSR"], ["amd_fidelityfx_framegeneration_dx12.dll", "FG"], ["amd_fidelityfx_loader_dx12.dll", "loader"]] },
  { id: "d3d12", title: "Agility SDK", repo: null, validated: "1.620.2", screen: ["d3d12"], files: [["D3D12Core.dll", null], ["d3d12SDKLayers.dll", null]] },
  { id: "vcrt", title: "Visual C++", repo: null, validated: "14.50.35719", screen: ["vcrt"], files: [["msvcp140.dll", null], ["vcruntime140.dll", null], ["vcruntime140_1.dll", null]] },
  { id: "mfg", title: "MFG Unlocker", repo: "dashdogy/MFG-Unlocker", validated: "1.7.3", screen: ["mfg"], files: [["MFGUnlocker.dll", null]] },
];
const LATEST: Record<string, string> = {
  xess: "v3.0.2", dlss: "v310.9.16", streamline: "v2.14.16", fsr: "v2.4.0", mfg: "v1.7.3", optiscaler: "v0.9.5", fakenvapi: "v1.4.1", sdl3: "release-3.4.22",
};
const short = (v: string) => v.split(".").slice(0, 3).join(".");
const flagsUp = () => {
  const q = typeof location !== "undefined" ? new URLSearchParams(location.search).getAll("mock") : [];
  return { update: q.includes("comp-update") && !mock.updated, published: q.includes("comp-published") };
};

/** Os pacotes de origem de um pacote da tela: o kit validou mais novo (update), o GitHub tem mais novo (published). */
function releases(id: CompPackageId, files: CompFile[]): CompRelease[] {
  const up = flagsUp();
  return CAT.filter((c) => c.screen.includes(id)).flatMap((c): CompRelease[] => {
    const mine = files.filter((x) => x.sha256 && c.files.some(([n]) => n.toLowerCase() === x.name.toLowerCase()));
    if (!mine.length) return [];
    const older = up.update && ((c.id === "xess" && id === "xemfg") || (c.id === "dlss" && id === "dlss"));
    const latest = up.published && c.id === "xess" ? "v3.1.0" : LATEST[c.id] ?? null;
    const status = !c.validated ? "unknown" : older ? "update" : up.published && c.id === "xess" ? "published" : "current";
    const parts = c.files.flatMap(([n, label]) => {
      const x = mine.find((m) => m.name.toLowerCase() === n.toLowerCase());
      if (!label || !x?.version) return [];
      return [{ label, version: !older ? short(x.version) : c.id === "dlss" ? "310.2.1" : label === "FG" ? "1.2.0" : short(x.version) }];
    });
    const flow = status === "update" && id === "xemfg" ? "profile" : null;
    return [{ id: c.id, title: c.title, repo: c.repo, validated: c.validated, installed: status === "current" || status === "published" ? c.validated : null, parts, latest, status, flow }];
  });
}

function pkg(id: CompPackageId, name: string, folder: string, files: CompFile[]): CompPackage {
  const order = ["verified", "extra", "tuned", "unverified", "different", "missing"];
  const state = files.reduce((w, x) => (order.indexOf(x.state) > order.indexOf(w) ? x.state : w), "verified" as CompFile["state"]);
  return { id, name, folder, state, version: files.find((x) => x.version)?.version ?? files[0]?.expected_version ?? null, files, releases: releases(id, files) };
}

/** O que o mock ja restaurou (e pode desfazer). */
const mock = { restored: new Set<string>(), undo: null as null | { id: string; at: string; files: string[] }, updated: false };
const gone = (missing: boolean, p: string) => missing && !mock.restored.has(p);

const missingFile = (x: CompFile): CompFile => ({ ...x, state: "missing", sha256: null, bytes: null, version: null });

export function mockComponents(missing: boolean, different: boolean): ComponentsStatus {
  const o = (r: Row) => f(r, "official", OFF);
  const k = (r: Row, restore?: CompRestore) => f(r, "kit", KIT, restore);
  const dlssg = o(["bin/dlss/nvngx_dlssg.dll", "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7", "310.9.16.0", 7506544]);
  const sli = o(["bin/streamline/sl.interposer.dll", "B1D7395AEBD7B9722841D64DCF7433680020B6A8E421F851C16D5BA0C2182EDF", "2.14.16.0", 652928]);
  const xell = k(["bin/xess/libxell.dll", "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7", "1.3.2.10", 415368], "native_build");
  const packages: CompPackage[] = [
    pkg("larp", "larp.exe", "bin", [{
      ...f(["bin/larp.exe", "91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5", "v1.3.0", 18115072], "native", origin("native", { stage: "C", folder: "etapa-C-xefg-xell", release: "v1.3.0" })),
      expected_version: null, expected_bytes: null,
    }]),
    pkg("d3d12", "D3D12 Agility SDK", "bin/D3D12", [
      o(["bin/D3D12/D3D12Core.dll", "70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0", "1.620.2.0", 4874024]),
      o(["bin/D3D12/d3d12SDKLayers.dll", "3140822F550003D322B0A0681E0C40AF7364C561296A1D7EEB96B3258C9CD32D", "1.620.2.0", 5832504]),
    ]),
    pkg("vcrt", "Visual C++ Runtime", "bin", [
      o(["bin/msvcp140.dll", "DEF46AA6A8F72F27BAFAC0C43334419486A4D1DCDB6C479A8EF7034B3E1FA4CB", "14.50.35719.0", 553552]),
      o(["bin/vcruntime140.dll", "184146852727A9DB4EEA06178716BEC3CDBB1015C911F6B0F915B184AD7775B2", "14.50.35719.0", 123472]),
      o(["bin/vcruntime140_1.dll", "E6BFB3662AB4B1969A73441DBE35C96D51441B6BFF8CF1FE7430BD5B246CA605", "14.50.35719.0", 47264]),
    ]),
    pkg("dlss", "NVIDIA DLSS", "bin/dlss", [
      o(["bin/dlss/nvngx_dlss.dll", "D00B5B0AB29C3CA101B70C3A5ECB3A01B7EF33766A3383A28A18623083E6123E", "310.9.16.0", 58956912]),
      o(["bin/dlss/nvngx_dlssd.dll", "B49435AE346F227FEAFE7BBE937D88277EA0EE7323975EC06488F377FDB46CEE", "310.9.16.0", 48343664]),
      gone(missing, dlssg.path) ? missingFile(dlssg) : dlssg,
    ]),
    pkg("streamline", "NVIDIA Streamline", "bin/streamline", [
      o(["bin/streamline/nvngx_dlssg.dll", "8D59D49B36410DD6B62FEF2503A5871D347415BD85D943FA0848563A95DD50C7", "310.9.16.0", 7506544]),
      o(["bin/streamline/sl.common.dll", "38EEA3B4209AFC455636EA372B5933D65FCC13BECEC6C84D101DCFC4D8648F75", "2.14.16.0", 843904]),
      o(["bin/streamline/sl.dlss_g.dll", "3ED9538DF724993BEA8A050195A6A78B9C8C8A566D5B05ADE477AAB3C390E90F", "2.14.16.0", 637056]),
      gone(different, sli.path) ? { ...sli, state: "different", sha256: "0BADF00D5EED0000000000000000000000000000000000000000000000001234", version: "2.15.0.0", bytes: 661120 } : sli,
      o(["bin/streamline/sl.pcl.dll", "5698C38E722318681F215C9FE68E45B9BEDD51378ACC699D8EEE26E961E57770", "2.14.16.0", 360064]),
      o(["bin/streamline/sl.reflex.dll", "443577E869352436FF7EC8F4D9C90418D3E95368436CE219261E0F4F07A38122", "2.14.16.0", 388736]),
    ]),
    pkg("fsr", "AMD FidelityFX (FSR)", "bin/fsr", [
      o(["bin/fsr/amd_fidelityfx_framegeneration_dx12.dll", "E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6", "4.0.2.4555", 29679376]),
      o(["bin/fsr/amd_fidelityfx_loader_dx12.dll", "E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB", "2.3.0.4555", 39184]),
      o(["bin/fsr/amd_fidelityfx_upscaler_dx12.dll", "AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE", "4.1.2.4555", 57664272]),
    ]),
    pkg("xess", "Intel XeSS / XeLL", "bin/xess", [
      gone(missing, xell.path) ? missingFile(xell) : xell,
      k(["bin/xess/libxess.dll", "251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7", "2.0.2.68", 77795704], "native_build"),
      k(["bin/xess/libxess_fg.dll", "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27", "1.3.1.78", 22957432], "native_build"),
    ]),
    pkg("mfg", "MFG Unlocker", "bin/mfg", [
      f(["bin/mfg/MFGUnlocker.dll", "AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C", "1.7.3.5", 15880704], "third_party", origin("third_party", { name: "MFG Unlocker", version: "1.7.3.5" })),
    ]),
    pkg("xemfg", "XeMFG (XeSS-FG + XeLL)", "bin/mfg/RTXMFG-XeSS", [
      k(["bin/mfg/RTXMFG-XeSS/libxell.dll", "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7", "1.3.2.10", 415368]),
      k(["bin/mfg/RTXMFG-XeSS/libxess_fg.dll", "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27", "1.3.1.78", 22957432]),
    ]),
  ];
  const all = packages.flatMap((p) => p.files);
  return {
    reference: "LarpCity v1.3.0 (NVIDIA)",
    build_line: "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)",
    exe: { kind: "native", version: "v1.3.0", stage: "C", features: "XeSS-FG + XeLL", short: "91A75A00" },
    verified: all.filter((x) => x.state === "verified" || x.state === "extra").length,
    total: all.length,
    missing: all.filter((x) => x.state === "missing").length,
    different: all.filter((x) => x.state === "different").length,
    packages,
    checked_at: new Date().toISOString().slice(0, 19),
    profile: "7-intel-nativo",
    undo: mock.undo,
  };
}

const flags = () => {
  const q = typeof location !== "undefined" ? new URLSearchParams(location.search).getAll("mock") : [];
  return { missing: q.includes("comp-missing"), different: q.includes("comp-different") };
};

function plan(paths: string[]): CompPlanItem[] {
  const { missing, different } = flags();
  const bad = mockComponents(missing, different).packages.flatMap((p) => p.files).filter((x) => x.state === "missing" || x.state === "different");
  return bad.filter((x) => !paths.length || paths.includes(x.path)).map((x) => {
    const local = x.path.endsWith("nvngx_dlssg.dll") ? "kit" : x.path.endsWith("sl.interposer.dll") ? "update_cache" : null;
    return {
      path: x.path, state: x.state, restore: x.restore, expected_sha256: x.expected_sha256,
      action: local ? "local_copy" : x.restore === "native_build" ? "native" : x.restore === "kit_profile" ? "profile" : "none",
      from: local, target: local ? null : "7-intel-nativo",
    } as CompPlanItem;
  });
}

export function mockCompPlan(paths: string[], running: boolean): CompPlan {
  return { items: plan(paths), game_running: running, busy: false };
}

export function mockCompRestore(paths: string[], running: boolean): CompRestoreReport {
  if (running) return { ok: false, items: [], undo_id: null, refused: "game_running", output: "" };
  const items = plan(paths).filter((i) => i.action !== "none");
  if (!items.length) return { ok: false, items: [], undo_id: null, refused: "nothing", output: "" };
  for (const i of items) mock.restored.add(i.path);
  const id = new Date().toISOString().replace(/\D/g, "").slice(0, 14);
  mock.undo = { id, at: new Date().toISOString().slice(0, 19), files: items.map((i) => i.path) };
  return { ok: true, items: items.map((i) => ({ path: i.path, ok: true, action: i.action, code: "restored", detail: null })), undo_id: id, refused: null, output: "" };
}

export function mockCompUndo(id: string, running: boolean): CompRestoreReport {
  if (running) return { ok: false, items: [], undo_id: null, refused: "game_running", output: "" };
  if (!mock.undo || mock.undo.id !== id) return { ok: false, items: [], undo_id: null, refused: "nothing", output: "" };
  const files = mock.undo.files;
  for (const p of files) mock.restored.delete(p);
  mock.undo = null;
  mock.updated = false;
  return { ok: true, items: files.map((p) => ({ path: p, ok: true, action: "local_copy", code: "undone", detail: null })), undo_id: null, refused: null, output: "" };
}

export function mockCompUpdate(pkgId: string, release: string, running: boolean): CompRestoreReport {
  if (running) return { ok: false, items: [], undo_id: null, refused: "game_running", output: "" };
  const p = mockComponents(false, false).packages.find((x) => x.id === pkgId);
  const r = p?.releases.find((x) => x.id === release);
  if (!p || !r || r.status !== "update" || !r.flow) return { ok: false, items: [], undo_id: null, refused: "nothing", output: "" };
  mock.updated = true;
  const id = new Date().toISOString().replace(/\D/g, "").slice(0, 14);
  const files = p.files.map((x) => x.path);
  mock.undo = { id, at: new Date().toISOString().slice(0, 19), files };
  return { ok: true, items: files.map((path) => ({ path, ok: true, action: "profile", code: "updated", detail: null })), undo_id: id, refused: null, output: "" };
}
