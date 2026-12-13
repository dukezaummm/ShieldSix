import { useState } from "react";
import { ShieldCheck } from "lucide-react";
import { api, type Lang } from "../api";
import { Modal } from "./Modal";
import { Pane } from "./Panel";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";

// Antivirus (dentro do PC Setup), opcional: so orientacao. O launcher nunca mexe no Microsoft
// Defender: o botao abre a Seguranca do Windows na pagina das configuracoes, num clique do usuario,
// e e ele quem adiciona (ou nao) a exclusao, com o administrador que o proprio Windows pede.

type Txt = {
  label: string; hint: string; lead: string; open: string; how: string; title: string; steps: string[];
  folder: string; folderUnknown: string; risk: string; opened: string; failed: string; close: string;
};

const PT: Txt = {
  label: "Antivírus (opcional)",
  hint: "Só se o Microsoft Defender deixa a compilação de shaders ou a abertura do jogo lentas.",
  lead: "Opcional. A análise em tempo real do Defender confere cada arquivo que o jogo grava no cache de shaders; uma exclusão da pasta da build pode deixar a primeira abertura e a compilação mais rápidas. O launcher não muda nada no antivírus: você decide e faz no Windows.",
  open: "Abrir Segurança do Windows", how: "Como fazer",
  title: "Exclusão no Microsoft Defender (opcional)",
  steps: [
    "Clique em \"Abrir Segurança do Windows\" (abre em Proteção contra vírus e ameaças > Configurações).",
    "Role até \"Exclusões\" e clique em \"Adicionar ou remover exclusões\". O Windows pede administrador.",
    "Clique em \"Adicionar uma exclusão\" > \"Pasta\" e escolha a pasta da build: {folder}.",
    "Para desfazer, volte na mesma tela e remova a exclusão.",
  ],
  folder: "a pasta da build", folderUnknown: "a pasta onde a build foi instalada",
  risk: "Uma pasta excluída não é analisada pelo Defender. Só exclua a pasta da build, nunca a pasta Downloads ou um disco inteiro.",
  opened: "Segurança do Windows aberta.", failed: "Não deu para abrir a Segurança do Windows", close: "Fechar",
};

const EN: Txt = {
  label: "Antivirus (optional)",
  hint: "Only if Microsoft Defender makes shader compiling or the game's start slow.",
  lead: "Optional. Defender's real-time scan checks every file the game writes to the shader cache; an exclusion for the build folder can make the first start and compiling faster. The launcher changes nothing in the antivirus: you decide and do it in Windows.",
  open: "Open Windows Security", how: "How to",
  title: "Microsoft Defender exclusion (optional)",
  steps: [
    "Click \"Open Windows Security\" (it opens at Virus & threat protection > Settings).",
    "Scroll to \"Exclusions\" and click \"Add or remove exclusions\". Windows asks for administrator.",
    "Click \"Add an exclusion\" > \"Folder\" and pick the build folder: {folder}.",
    "To undo, go back to the same screen and remove the exclusion.",
  ],
  folder: "the build folder", folderUnknown: "the folder the build was installed to",
  risk: "An excluded folder is not scanned by Defender. Only exclude the build folder, never the Downloads folder or a whole drive.",
  opened: "Windows Security opened.", failed: "Could not open Windows Security", close: "Close",
};

const txt = (l: Lang): Txt => (l === "en" ? EN : PT);

/** `folder`: a pasta da build como a linha Pastas do PC Setup mostra (encurtada), quando conhecida. */
export function DefenderPane({ folder }: { folder?: string }) {
  const { lang } = useI18n();
  const tx = txt(lang);
  const { toast } = useStore();
  const [open, setOpen] = useState(false);
  const openSettings = async () => {
    try {
      await api.openDefenderSettings();
      toast(tx.opened, "ok");
    } catch {
      // o erro ja foi para o toast (api/index.ts), sem o texto cru
    }
  };
  return (
    <Pane label={tx.label} hint={tx.hint} actions={<>
      <button type="button" className="btn sub sm" onClick={() => setOpen(true)}>{tx.how}</button>
      <button type="button" className="btn sub sm" onClick={() => void openSettings()}><ShieldCheck size={13} aria-hidden /> {tx.open}</button>
    </>}>
      <p className="sub small">{tx.lead}</p>
      {open && (
        <Modal title={tx.title} onClose={() => setOpen(false)} cancelLabel={tx.close}>
          <ol className="small">
            {tx.steps.map((s, i) => <li key={i}>{tpl(s, { folder: folder ? `${tx.folder} (${folder})` : tx.folderUnknown })}</li>)}
          </ol>
          <p className="sub small">{tx.risk}</p>
          <button type="button" className="btn sub sm" onClick={() => void openSettings()}><ShieldCheck size={13} aria-hidden /> {tx.open}</button>
        </Modal>
      )}
    </Pane>
  );
}
