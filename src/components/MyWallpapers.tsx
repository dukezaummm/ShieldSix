import { useCallback, useEffect, useState } from "react";
import { ImageOff, ImagePlus, Trash2 } from "lucide-react";
import { api, errorText, quietApi, type Wallpaper } from "../api";
import { useI18n } from "../i18n";
import {
  BANNERS, chosenId, forgetWallpaper, setBanner, takeGoneNotice, useBanner, useGoneNotice, useWallpaperThumb, wallId, wallpaperMissing,
} from "../lib/banners";
import { useStore } from "../state/store";
import { Modal } from "./Modal";

/** Aviso unico quando a imagem escolhida sumiu ou nao abre mais (tambem na abertura do launcher, nao
 *  so no Sobre). Fica montado no Shell; espera a tela de abertura do jogo sair para o toast nao sumir por tras. */
export function WallpaperNotice() {
  const { t } = useI18n();
  const { toast, splash } = useStore();
  const pending = useGoneNotice();
  useEffect(() => {
    if (pending && !splash && takeGoneNotice()) toast(t.about.wall.gone, "warn");
  }, [pending, splash, toast, t]);
  return null;
}

/** Uma miniatura reduzida (feita uma vez no canvas); imagem que nao abre mostra o estado de erro. */
function WallOpt({ w, on, label, brokenLabel, removeLabel, onPick, onRemove }: {
  w: Wallpaper; on: boolean; label: string; brokenLabel: string; removeLabel: string; onPick: () => void; onRemove: () => void;
}) {
  const thumb = useWallpaperThumb(w.name);
  const bad = thumb === false;
  return (
    <div className={`wall-opt${on ? " on" : ""}${bad ? " bad" : ""}`}>
      <button
        type="button" role="radio" aria-checked={on} aria-disabled={bad || undefined} title={bad ? brokenLabel : label} className="banner-opt"
        onClick={bad ? undefined : onPick}
      >
        {bad ? (
          <span className="banner-thumb wall-bad" aria-hidden><ImageOff size={18} /></span>
        ) : (
          <span className={`banner-thumb${thumb ? "" : " wall-wait"}`} style={thumb ? { backgroundImage: `url("${thumb}")`, backgroundPosition: "50% 50%" } : undefined} aria-hidden />
        )}
        <span className="banner-name">{bad ? brokenLabel : label}</span>
      </button>
      <button type="button" className="wall-del" aria-label={removeLabel} title={removeLabel} onClick={onRemove}>
        <Trash2 size={12} aria-hidden />
      </button>
    </div>
  );
}

/** Sobre > Visual: "Meus wallpapers". Adicionar abre o seletor (so imagens), o backend copia para a
 *  pasta de dados do launcher; cada um tem selecionar e remover (com confirmacao). Nada sai do PC. */
export function MyWallpapers() {
  const { t } = useI18n();
  const x = t.about.wall;
  const { toast } = useStore();
  useBanner(); // re-renderiza quando a escolha ou uma imagem muda
  const sel = chosenId();
  const [list, setList] = useState<Wallpaper[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [ask, setAsk] = useState<Wallpaper | null>(null);
  const [removing, setRemoving] = useState(false);

  const errText = useCallback((e: unknown) => {
    const code = errorText(e);
    if (code === "wallpaper:type") return x.errType;
    if (code === "wallpaper:size") return x.errSize;
    if (code === "wallpaper:image") return x.errImage;
    if (code === "wallpaper:read") return x.errRead;
    return x.errOther;
  }, [x]);

  const load = useCallback(async () => {
    try {
      const l = await quietApi.wallpaperList();
      setList(l);
      // a imagem escolhida nao esta mais na pasta: volta ao padrao (o aviso sai pelo WallpaperNotice)
      const cur = chosenId();
      if (cur.startsWith("w:") && !l.some((w) => wallId(w.name) === cur)) wallpaperMissing(cur.slice(2));
    } catch { setList([]); }
  }, []);
  useEffect(() => { void load(); }, [load]);

  const add = async () => {
    setAdding(true);
    try {
      const path = await api.pickFile(x.pickTitle, x.pickFilter, ["png", "jpg", "jpeg", "webp"]);
      if (path) {
        const w = await quietApi.wallpaperAdd(path);
        setList((l) => [w, ...(l ?? []).filter((o) => o.name !== w.name)]);
        setBanner(wallId(w.name));
        toast(x.added, "ok");
      }
    } catch (e) {
      toast(errText(e), "warn");
    } finally {
      setAdding(false);
    }
  };

  const remove = async () => {
    if (!ask) return;
    setRemoving(true);
    try {
      await quietApi.wallpaperRemove(ask.name);
      setList((l) => (l ?? []).filter((o) => o.name !== ask.name));
      forgetWallpaper(ask.name);
      toast(x.removed, "ok");
      setAsk(null);
    } catch (e) {
      toast(errText(e), "warn");
    } finally {
      setRemoving(false);
    }
  };

  const n = (i: number) => `${x.item} ${i + 1}`;
  return (
    <div className="wall">
      <div className="wall-h">
        <div className="wall-ht">
          <b>{x.title}</b>
          <span>{x.desc}</span>
        </div>
        <button type="button" className="btn sub sm" disabled={adding} onClick={() => void add()}>
          <ImagePlus size={13} aria-hidden />{x.add}
        </button>
      </div>
      {list && list.length > 0 ? (
        <div className="banner-pick wall-pick" role="radiogroup" aria-label={x.title}>
          {list.map((w, i) => (
            <WallOpt
              key={w.name} w={w} on={sel === wallId(w.name)} label={n(list.length - 1 - i)} brokenLabel={x.broken} removeLabel={x.remove}
              onPick={() => setBanner(wallId(w.name))} onRemove={() => setAsk(w)}
            />
          ))}
        </div>
      ) : list ? <p className="help-p wall-empty">{x.empty}</p> : null}
      {sel.startsWith("w:") && (
        <button type="button" className="btn sub sm wall-reset" onClick={() => setBanner(BANNERS[0].id)}>{x.useDefault}</button>
      )}
      {ask && (
        <Modal
          title={x.removeTitle} tone="danger" confirmLabel={x.remove} onConfirm={() => void remove()}
          onClose={() => { if (!removing) setAsk(null); }} busy={removing}
        >
          <p>{x.removeBody}</p>
        </Modal>
      )}
    </div>
  );
}
