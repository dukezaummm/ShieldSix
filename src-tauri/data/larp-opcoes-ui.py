# Gera src-tauri/data/larp-opcoes-ui.json (a tela "Opcoes do LARP" do ShieldSix e o options.rs) a partir de
# larp-opcoes.json (o catalogo verificado) e dos textos PT/EN (larp-opcoes-textos.json), na mesma pasta.
# Uso: python -I src-tauri/data/larp-opcoes-ui.py
# Cada opcao ganha: textos PT (acentuados) e EN, a regra de valores que o backend valida (lista branca),
# o acesso (write | profile | kit | fixed | info | dev), a secao (main | experimental | dev) e marcas.
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
cat = json.load(open(os.path.join(HERE, 'larp-opcoes.json'), encoding='utf-8'))
_t = json.load(open(os.path.join(HERE, 'larp-opcoes-textos.json'), encoding='utf-8'))
tr, shared = _t['options'], _t['shared']

# Textos de jogador (larp-opcoes-jogador.json): o que a tela mostra de cada opcao sem nome interno,
# variavel, arquivo de configuracao, script ou termo de desenvolvedor. by_text troca um texto igual em
# toda opcao (chave "campo|texto PT original"), by_id troca o campo de uma opcao. Depois confere: um texto
# visivel com termo proibido para a geracao (o teste player_text do backend confere o mesmo).
# Uso so da camada, sobre um larp-opcoes-ui.json pronto: python -I larp-opcoes-ui.py --so-jogador [arquivo]
PLAYER = json.load(open(os.path.join(HERE, 'larp-opcoes-jogador.json'), encoding='utf-8'))
VISIBLE = ('label', 'desc', 'def', 'apply', 'gpu', 'f10', 'risk', 'conf', 'note', 'nativeNote')
BANNED = re.compile(r'LARP_|\benv\b|\.ps1\b|preced[eê]ncia|precedence|quem vence|testad[oa]|\buntested\b|\btested\b|n[aã]o verificad|\bunverified\b'
                    r'|\bGTA\b|grand theft|rockstar|\blucia\b|leonida|\b(settings|options|controls|menu_style)\.ini\b|device lost|\bRVA\b|\(CLI\)|\.rs\b'
                    r'|\w\.(ini|dll|asi|exe|ps1|log|json|toml|pdb)\b|docs/|(?<!\w)(bin|mods|data|installer|backups)\\|(?<![0-9a-z])0x[0-9a-f]{3,}', re.I)


def _fields(o):
    for f in VISIBLE:
        if o.get(f):
            yield f, o[f]
    for k, v in (o.get('impact') or {}).items():
        if v:
            yield 'impact.' + k, v


def player(opts):
    by_text, by_id = PLAYER['by_text'], PLAYER['by_id']
    for o in opts:
        for f, v in list(_fields(o)):
            new = by_id.get(o['id'], {}).get(f) or by_text.get(f + '|' + v['pt'])
            if new:
                if f.startswith('impact.'):
                    o['impact'][f[7:]] = {'pt': new['pt'], 'en': new['en']}
                else:
                    o[f] = {'pt': new['pt'], 'en': new['en']}
    # by_re: trecho trocado por expressao regular em todo campo visivel (pt e en a parte)
    subs = [(re.compile(r['re']), r['pt'], r['en']) for r in PLAYER.get('by_re', [])]
    for o in opts:
        for f, v in list(_fields(o)):
            new = {l: v.get(l) for l in ('pt', 'en')}
            for rx, pt, en in subs:
                for l, rep in (('pt', pt), ('en', en)):
                    if new[l]:
                        new[l] = rx.sub(lambda _m, rep=rep: rep, new[l])
            if new != {l: v.get(l) for l in ('pt', 'en')}:
                if f.startswith('impact.'):
                    o['impact'][f[7:]] = new
                else:
                    o[f] = new
    bad = [(o['id'], f, l, v[l]) for o in opts for f, v in _fields(o) for l in ('pt', 'en') if v.get(l) and BANNED.search(v[l])]
    if bad:
        raise SystemExit('texto de bastidor na tela (larp-opcoes-jogador.json):\n' + '\n'.join('%s %s.%s: %s' % b for b in bad[:40]))
    return opts


if '--so-jogador' in sys.argv:
    # opcional: outro arquivo depois da chave (ex.: uma copia do index)
    _i = sys.argv.index('--so-jogador') + 1
    _ui = sys.argv[_i] if _i < len(sys.argv) else os.path.join(HERE, 'larp-opcoes-ui.json')
    _res = json.load(open(_ui, encoding='utf-8'))
    player(_res['options'])
    json.dump(_res, open(_ui, 'w', encoding='utf-8', newline='\n'), ensure_ascii=False, indent=0)
    sys.exit(0)

def sh(s):
    if not s:
        return None
    t = shared.get(s)
    if not t:
        raise SystemExit('sem traducao: %r' % s)
    return {'pt': t['pt'], 'en': t['en']}

RES = ['3840x2160', '5120x1440', '3440x1440', '2560x1440', '1920x1080', '1664x936', '1280x720']  # LARP_NATIVE_OUTPUT/SIZE (1.3.0)
B01 = {'values': ['0', '1']}
# Regras das variaveis de ambiente cujo campo values e texto (o resto sai da lista do catalogo).
ENV_RULES = {
    'LARP_DLSS_PRESET': {'values': [chr(c) for c in range(ord('A'), ord('O') + 1)]},
    'LARP_DITTOSR_PATH': {'path': 'dir'}, 'LARP_STREAMLINE_DIR': {'path': 'dir'},
    'LARP_MFG_UNLOCKER_DLL': {'path': 'dll'}, 'LARP_SDL_PATH': {'path': 'dir'}, 'LARP_XESS_PATH': {'path': 'dir'},
    'LARP_STREAMLINE_VERIFY': B01, 'LARP_SL_BUFFERS': {'num': 'int', 'min': 2, 'max': 8},
    'LARP_FG_HUDLESS': B01, 'LARP_FG_PACE_MADE': B01, 'LARP_FSR_AUTO_EXPOSURE': B01,
    'LARP_FSR_PRE_EXPOSURE': {'num': 'float', 'min': 0.0001, 'max': 100},
    'LARP_REFLEX_SLEEP': B01, 'LARP_NO_TEARING': B01, 'LARP_WAIT_SPIN_US': {'num': 'int', 'min': 0, 'max': 200},
    'LARP_CORES': {'values': ['fast', 'title', 'free']},
    'LARP_PRELOAD_THREADS': {'values': ['low', 'medium', 'high', 'max'], 'num': 'int', 'min': 1, 'max': 32},
    'LARP_PRELOAD_CPU': {'values': ['low', 'medium', 'high', 'max'], 'num': 'int', 'min': 1, 'max': 32},
    'LARP_PIPELINE_HOLD_PRIORITY': {'values': ['below', 'normal']},
    'LARP_PRELOAD_FLUSH_S': {'num': 'int', 'min': 0, 'max': 86400},
    'LARP_QUAD_VARIANT_WAIT': B01, 'LARP_KEEP_DRAWN_PIPELINES': B01,
    'LARP_PIPELINE_WAIT_MS': {'num': 'int', 'min': 0, 'max': 60000},
    'LARP_WORKER_STACK_MB': {'num': 'int', 'min': 0, 'max': 1024},
    'LARP_GUARD_HOT': {'num': 'int', 'min': 0, 'max': 10000},
    'LARP_WARM_MANIFEST': {'values': ['on', 'off', 'verify']},
    'LARP_PIPELINE_BLOBS_MEMORY_MB': {'num': 'int', 'min': 0, 'max': 65536},
    'LARP_DSTORAGE_WORKERS': {'num': 'int', 'min': 1, 'max': 64},
    'LARP_DSTORAGE_STAGING_MB': {'num': 'int', 'min': 16, 'max': 512},
    'LARP_DSTORAGE_CACHE_GB': {'num': 'int', 'min': 0, 'max': 4096},
    'LARP_HOST_RAM_FLOOR_MB': {'num': 'int', 'min': 0, 'max': 65536},
    'LARP_OWNERLESS_VIEWS': {'num': 'int', 'min': 0, 'max': 16777216},
    'LARP_KEPT_MIPS_MB': {'num': 'int', 'min': 0, 'max': 8192},
    'LARP_FAST_HEAP_TABLES': B01, 'LARP_OPT_COPY_BATCH': B01, 'LARP_OPT_VIEW_MIRROR': B01,
    'LARP_OPT_LIST_REUSE': B01, 'LARP_OPT_RELEASE_HELD': B01, 'LARP_OPT_SKIP_UNTOUCHED_LISTS': B01,
    'LARP_RESIDENCY_PRIORITY': B01, 'LARP_TEXTURE_AT_CACHE': B01, 'LARP_COPY_MEMO': B01,
    'LARP_TITLE_MEMORY': {'values': ['process', 'title']}, 'LARP_ALIAS_SHARE': {'values': ['1', '0']},
    # subrender.rs:624-636: 5 (BUILT) deixa o jogo como e, 6..8 sobe; outro numero e ignorado com aviso
    'LARP_SUBRENDER_WORKERS': {'num': 'int', 'min': 5, 'max': 8},
    'LARP_RT_POSITIONS_MB': {'num': 'int', 'min': 1, 'max': 4095},
    'LARP_HOST_FLOAT': {'num': 'int', 'min': 0, 'max': 7},
    'LARP_AUDIO_LOCK': B01, 'LARP_NATIVE_OUTPUT': {'values': RES}, 'LARP_NATIVE_SIZE': {'values': RES},
    'LARP_DARK_TITLE': {'values': ['auto', '1', '0']}, 'LARP_BORDERLESS_COMPOSED': B01, 'LARP_BORDERLESS_EXACT': B01,
    'LARP_SKIP_BINK': {'values': ['0', '1', 'all']},
    'LARP_HDR_MAX_NITS': {'num': 'int', 'min': 200, 'max': 10000},
    'LARP_HDR_PAPER_WHITE': {'num': 'int', 'min': 80, 'max': 500},
    'LARP_DS_TRIGGER_RUMBLE': {'values': ['wall']},
    'LARP_DS_TOUCHPAD': {'values': ['0', 'map', 'auto', 'split']},
    'LARP_DUALSENSE': {'values': ['0', '1']},
    'LARP_MOUSE_CAMERA': {'values': ['direct', 'stick']},
    # mousehook.rs:48,87-91: so 0.00005..=0.05; fora disso o LARP usa 0.0015
    'LARP_MOUSE_CAMERA_SENS': {'num': 'float', 'min': 0.00005, 'max': 0.05},
    'LARP_MAP_MOUSE': {'values': ['on', '0', 'wheel']}, 'LARP_MAP_WHEEL_INVERT': B01, 'LARP_MAP_DRAG_INVERT': B01,
    'LARP_MAP_DRAG_SENS': {'num': 'float', 'min': 0.05, 'max': 50},
    'LARP_IME_DETACH': B01, 'LARP_XMA_PRIORITY': {'num': 'int', 'min': -2, 'max': 2},
    'LARP_XEFG_BUFFERS': {'num': 'int', 'min': 2, 'max': 8},
    # LARP 1.3.0 aceita 1..1000 (larp-hle settings.rs Target::Field); o launch.ps1 do pacote so 30/40/60/120/240,
    # por isso o valor livre vai como variavel (medir.ps1 -Extra, depois do options.ini)
    'LARP_FRAME_RATE': {'num': 'int', 'min': 1, 'max': 1000},
    # LARP v1.3.1-rc.4 e builds nativas D/E: ligadas por padrao, 0 desliga (o resto sai da lista do catalogo)
    'LARP_KEEP_DISPLAY': B01, 'LARP_TILES_AFTER_COPIES': B01, 'LARP_SESSION_WATCH': B01, 'LARP_OPT_FENCE_WAIT': B01,
    # etapa J (placement.rs title_priority_max_from): auto, ou um numero -2..15 (o LARP limita a essa faixa);
    # off (ou qualquer outra palavra) = sem teto e sem gancho, igual ao rc.4
    'LARP_TITLE_PRIORITY_MAX': {'values': ['off', 'auto'], 'num': 'int', 'min': -2, 'max': 15},
    # etapa Z (mega da9942c): audio.rs lead_ms_from (ms, o LARP limita a 500; 1 = 60 ms), dstorage.rs
    # file_reads (1..=64), pager.rs keep_pages_asked (MB), drivercache.rs parse_switch (1/on = 60 s,
    # report, ou N >= 2 segundos)
    'LARP_AUDIO_BUFFER_MS': {'num': 'int', 'min': 0, 'max': 500},
    'LARP_DSTORAGE_FILE_READS': {'num': 'int', 'min': 1, 'max': 64},
    'LARP_ARENA_KEEP': {'num': 'int', 'min': 0, 'max': 4096},
    'LARP_DRIVER_CACHE_TRIM': {'values': ['0', '1', 'report'], 'num': 'int', 'min': 2, 'max': 3600},
    # lote U (lane-U 5688f618, so lido pela etapa U e pelas feitas sobre ela): poolheap.rs init_asked
    # (so 0 desliga), make.rs pipeline_banner_asked (startup | off/0), in_world_workers (n >= 1, o LARP
    # limita ao numero da espera), mip_bias.rs parse (auto | auto-soft | numero, preso a -16..16)
    'LARP_ALIAS_INIT': {'values': ['1', '0']},
    'LARP_PIPELINE_BANNER': {'values': ['startup', 'off']},
    'LARP_IN_WORLD_PIPELINE_WORKERS': {'num': 'int', 'min': 1, 'max': 64},
    'LARP_MIP_BIAS': {'values': ['auto', 'auto-soft'], 'num': 'float', 'min': -16, 'max': 16},
}
# Valores de uma lista lidos so por algumas builds (rule.only; options.rs Rule::value_fits): a tela so
# oferece e o backend so grava com o larp.exe de uma delas. Resolucoes: 3840x1200 desde o rc.4
# (settings.rs do rc.4 e do v1.3.1), as do C05-07 so na etapa Z (mega larp-game/src/settings.rs:377-391).
# (O 20 fps do V55-E11 fica so no texto de settings:frame_rate: a linha e informativa neste pacote.)
VALUE_BUILDS = {
    'settings:resolution': {'3840x1200': ['rc4'], '1600x900': ['Z'], '5120x2160': ['Z'], '3840x1600': ['Z'], '2560x1080': ['Z'], '3840x1080': ['Z']},
}
# Gamma: o F10 da etapa Z grava o rotulo (passo x 1.6/30 + 1.6, "2.40" no passo 15; C05-08, mega
# larp-game/src/settings.rs:731-750) e o LARP ainda le um numero como o passo. A tela grava o passo (lido
# por toda build) e aceita o rotulo que o F10 gravou sem trocar (rule.labels: rotulo -> passo).
GAMMA_LABELS = {'%.2f' % (1.6 + n * 1.6 / 30): str(n) for n in range(31)}
assert len(GAMMA_LABELS) == 31 and GAMMA_LABELS['2.40'] == '15' and GAMMA_LABELS['3.20'] == '30'
# Builds que leem cada opcao (campo builds do catalogo): rc4 = LARP v1.3.1-rc.4 (oficial ou nativa sobre
# ela); uma letra (D, E, F, J...) = a etapa nativa do kit que trouxe a opcao, lida por ela e por toda
# etapa feita sobre ela (basedOn do BUILD-NATIVA.json; build_id.rs option_tokens/lineage): etapa nova nao
# pede lista aqui. Sem o campo: toda build. A tela so oferece e o backend (options.rs build_tokens) so
# grava e passa a opcao quando o larp.exe instalado e uma delas.
BUILD_TOKEN = re.compile(r'^(rc4|[A-Z])$')
# Variaveis que o pacote ja decide: o launcher nao troca.
ENV_FIXED = {
    'LARP_CACHE_DIR': ('bin\\launch.ps1 define a pasta cache\\ do pacote; trocar perde o cache de shaders.',
                       'bin\\launch.ps1 sets the package\'s cache\\ folder; changing it loses the shader cache.'),
    'LARP_DATA_DIR': ('bin\\launch.ps1 define a pasta data\\ do pacote (saves e configurações).',
                      'bin\\launch.ps1 sets the package\'s data\\ folder (saves and settings).'),
    'LARP_DLSS_PATH': ('bin\\launch.ps1 define bin\\dlss.', 'bin\\launch.ps1 sets bin\\dlss.'),
    'LARP_FSR_PATH': ('bin\\launch.ps1 define bin\\fsr.', 'bin\\launch.ps1 sets bin\\fsr.'),
    'LARP_GAME_DIR': ('A pasta do jogo vem de game-dir.txt (Sobre > pasta do jogo).', 'The game folder comes from game-dir.txt (About > game folder).'),
    'LARP_CONTROLS_INI': ('Esta tela edita o controls.ini que o LARP encontra (aba Mouse e teclado).', 'This page edits the controls.ini LARP finds (Mouse and keyboard tab).'),
    'LARP_HOST_NAME': ('Nome do processo hospedeiro: não é escolha de jogador.', 'Host process name: not a player choice.'),
}
KIT_LINK = {
    'settings:upscaler_mode': 'tweak', 'settings:object_detail_distance': 'tweak',
    'options:stream_budget': 'stream', 'cli:run:--stream-budget': 'stream', 'menu:stream_budget': 'stream',
    'launch:-SeriesS': 'console', 'cli:run:--console': 'console', 'menu:console': 'console', 'cli:nv-profile': 'heap',
}
# Escolhas do kit que ficam livres quando o kit nao as segura: upscaler_mode e do tweak desempenho
# so com ele ligado (duke.ps1 Test-TweakOn: as duas linhas com os valores do tweak); desligado, a tela
# grava como uma opcao comum (options.rs kit_free); a distancia de detalhe, a outra linha do tweak, tambem. A regra e os valores do LARP (settings.rs:321-336).
KIT_FREE = {'settings:upscaler_mode', 'settings:object_detail_distance'}
# Opcoes que saem de Experimental para a secao normal: grupo da tela, impacto e marcas revistos. A secao
# do settings.ini continua a do LARP ([untested], onde o F10 as grava).
PROMOTE = {
    # settings.rs:640 (larp-game): F32 em 0x620, valores -2, -1, -0.5, 0, 0.5, 1; ao vivo (When::Now).
    # Fica junto do upscaler: e quando ele renderiza abaixo da saida que as texturas perdem nitidez.
    # Sem marca de reduz grafico: o padrao e os valores <= 0 nao reduzem; acima de 0 suaviza (no texto).
    'settings:texture_level_bias': {
        'g': 1, 'lowers': False, 'latency': False,
        'impact': {
            'quality': {'pt': 'abaixo de 0 mais nítido (muito baixo pode cintilar); acima de 0 mais suave', 'en': 'below 0 sharper (too low may shimmer); above 0 softer'},
            'performance': {'pt': 'mais nítido custa um pouco de VRAM e banda', 'en': 'sharper costs a little VRAM and bandwidth'},
            'latency': {'pt': 'nenhum', 'en': 'none'},
        },
    },
    # mip_bias.rs (lane-U): auto-soft = log2(render/saida), auto = a regra mais forte. Vai para Graficos,
    # junto da qualidade das texturas: Desligado (padrao), Suave (auto-soft), Forte (auto). Fora das Recomendadas.
    'env:LARP_MIP_BIAS': {
        'g': 0, 'lowers': False, 'latency': False,
        'impact': {
            'quality': {'pt': 'texturas mais nítidas com upscaler; Forte pode tremular', 'en': 'sharper textures with an upscaler; Strong may shimmer'},
            'performance': {'pt': 'quase nenhum', 'en': 'almost none'},
            'latency': {'pt': 'nenhum', 'en': 'none'},
        },
    },
}
# Experimentais na tela que o F10 grava em [picture] (larp-game settings.rs Page::Picture, etapa U lote B5R #24).
PICTURE_EXPERIMENTAL = {'settings:depth_of_field', 'settings:heat_haze', 'settings:dark_edges'}
# Melhorias do motor 0.4.7 ligadas por padrao (secao "Melhorias da 0.4.7"): a tela mostra a escolha
# "padrao" (sem a variavel, ligado) com rotulo proprio (def) e cada valor com o seu (v); o valor que
# desliga e gravado como o motor le (0, 127 na matematica rapida, 1000 na devolucao de memoria), nunca a
# linha tirada. options.tsx Control (pick); a regra continua so os valores de v.
_ON = {'pt': 'Ligado (padrão)', 'en': 'On (default)'}
_OFF = {'pt': 'Desligado', 'en': 'Off'}
PICK = {'env:LARP_' + k: {'def': _ON, 'v': {'0': _OFF}} for k in (
    'ALIAS_LET_GO', 'COLD_SKIP', 'LIGHT_REFRESH', 'OPT_FEED_UNLOCKED', 'BARRIER_MERGE', 'WARM_V2',
    'STREAM_KEEP_POOL', 'CULL_FIRST', 'ASYNC_RESIDENT', 'FILLED_LEVELS', 'SUN_TILE_COUNT',
    'TRANSITION_RUNS', 'COALESCE_LIST_BARRIERS', 'TWIN_VERSIONING')}
PICK.update({
    # main.rs purge_delay_asked: 1000 ms = o padrao do proprio mimalloc (como antes da 0.4.7)
    'env:LARP_MIMALLOC_PURGE_DELAY': {'def': _ON, 'v': {'1000': _OFF}},
    # 127 = a limpeza da 0.4.x, sem INT_RANGE nem as formas rapidas de float
    'env:LARP_SHADER_OPT': {'def': _ON, 'v': {'127': _OFF}},
    'env:LARP_SHADER_OPTIN': {'def': _ON, 'v': {'0': _OFF, 'all': {'pt': 'Todas', 'en': 'All'}}},
    # sem a variavel: clear (so os alvos de desenho); 1 tambem as copias; 0 nada
    'env:LARP_ALIAS_ZERO': {'def': {'pt': 'Padrão', 'en': 'Default'}, 'v': {'0': _OFF, '1': {'pt': 'Completo', 'en': 'Full'}}},
    # sem a variavel: placas de ate 12 GB; 1 ate 16 GB; 0 desliga
    'env:LARP_ALIAS_SHARE_BY_NEED': {'def': {'pt': 'Automático', 'en': 'Automatic'}, 'v': {'0': _OFF, '1': {'pt': 'Também em 16 GB', 'en': 'Also on 16 GB'}}},
    # 0.4.8 (list/thin.rs requested): 1 sempre; auto a camada decide (adapt.rs).
    # Fica em Desempenho e memoria, secao normal, fora das Melhorias da 0.4.7.
    # 0.5.0 (fsr.rs fsr_version_override, so AMD): sem a variavel o runtime escolhe; 4 ou 3.1 fixam a versao
    'env:LARP_DLSS_INT8': {'def': {'pt': 'Desligado', 'en': 'Off'}, 'v': {'auto-int8': {'pt': 'Qualidade', 'en': 'Quality'}, 'auto-perf': {'pt': 'Desempenho', 'en': 'Performance'}}},
    'env:LARP_FSR_VERSION': {'def': {'pt': 'Automático', 'en': 'Automatic'}, 'v': {'4': {'pt': 'FSR 4', 'en': 'FSR 4'}, '3.1': {'pt': 'FSR 3.1', 'en': 'FSR 3.1'}}},
    # 0.5.0: ligado sem a variavel (como a VODKA); 0 desliga, 1 sempre, auto a camada decide.
    'env:LARP_DEFER_LISTS': {'def': _ON,
                             'v': {'0': _OFF, '1': {'pt': 'Sempre', 'en': 'Always'}, 'auto': {'pt': 'Automático', 'en': 'Automatic'}}},
    # 0.5.1 (lane-U l056-memshare, cardmem.rs share_over): sem a variavel, a linha de 25%; ligado grava 15
    'env:LARP_ALIAS_SHARE_OVER': {'def': _OFF, 'v': {'15': {'pt': 'Ligado', 'en': 'On'}}},
    # 0.5.1 (lane-U l056-memtex, mips.rs): sem a variavel, desligado; ligado grava auto (so placa de ate 8 GiB)
    'env:LARP_TEX_TOP_MIP_DROP': {'def': _OFF, 'v': {'auto': {'pt': 'Ligado', 'en': 'On'}}},
    # 0.5.1 (lane-U l057-rcas, sharpen.rs): sem a variavel, o NIS de antes; rcas ou cas trocam o filtro sob DLSS e XeSS
    'env:LARP_SHARPENER': {'def': {'pt': 'NIS (padrão)', 'en': 'NIS (default)'}, 'v': {'rcas': {'pt': 'RCAS', 'en': 'RCAS'}, 'cas': {'pt': 'CAS', 'en': 'CAS'}}},
})
INFO = {
    'settings:frame_rate': ('Sem efeito neste pacote: bin\\launch.ps1 sempre define LARP_FRAME_RATE a partir de options.ini, que vence esta linha e a do F10. Use "Taxa de quadros" (options.ini).',
                            'No effect in this package: bin\\launch.ps1 always sets LARP_FRAME_RATE from options.ini, which wins over this line and the F10 one. Use "Frame rate" (options.ini).'),
    'cli:run:--lang': ('bin\\launch.ps1 não passa --lang: use "Idioma" (settings.ini language).', 'bin\\launch.ps1 does not pass --lang: use "Language" (settings.ini language).'),
    'cli:run:--card-budget': ('bin\\launch.ps1 não passa --card-budget: use "Orçamento da placa" (menu_style.ini card_budget), que o LARP lê quando a linha de comando não traz.',
                              'bin\\launch.ps1 does not pass --card-budget: use "Card budget" (menu_style.ini card_budget), which LARP reads when the command line gives none.'),
    'menu:graphics_preset': ('Ação do F10 (não é um valor guardado): use no jogo, F10 > Imagem. O F10 guarda o que muda e permite voltar (restore).',
                             'An F10 action (not a stored value): use it in game, F10 > Picture. F10 keeps what it changes and can undo it (restore).'),
    'menu:panel_shown': ('Estado do painel na tela, não é salvo: F9 no jogo.', 'What the panel shows now, not saved: F9 in game.'),
}

# Do perfil de Tecnologias, mas livres na tela de Opcoes (o jogador ajusta item a item por cima do perfil).
# mfg_unlocker e fg_backend continuam do perfil: options.rs xess_fg_menu grava os dois quando o XeSS gera.
FREE_PROFILE = {'settings:upscaler', 'settings:frame_generation', 'settings:frame_generator'}

def rule_of(x):
    v = x['values']
    if x['id'] in ('menu:prompts',):
        return {'values': ['auto', 'xbox', 'playstation', 'keys']}
    if x['id'] in ('menu:ds_triggers',):
        return {'values': ['1', '0']}
    if x['source'] == 'env':
        if x['key'] in ENV_RULES:
            return ENV_RULES[x['key']]
        if isinstance(v, list):
            return {'values': v}
        return None
    if x['source'] == 'controls.ini':
        if x['type'].startswith('tecla'):
            return {'keys': True}
        if isinstance(v, list):
            return {'values': v}
        rng = {'controls:sensitivity': (0.01, 10), 'controls:walk_scale': (0.1, 0.95), 'controls:ads_sensitivity': (0.1, 2.0), 'controls:stick_drag_range': (50, 5000)}
        lo, hi = rng[x['id']]
        return {'num': 'float', 'min': lo, 'max': hi}
    if x['id'] == 'settings:object_detail_distance':
        # os valores do LARP para a distancia de detalhe (duke.ps1, linha do tweak desempenho)
        return {'values': ['0.25', '0.5', '0.75', '1', '1.5', '2', '4']}
    if x['id'] == 'settings:preload_threads':
        # etapa U (larp-hle settings.rs LAYER_KEYS, b8fd70ba): as palavras do LARP_PRELOAD_THREADS ou 1..32
        return {'values': list(v), 'num': 'int', 'min': 1, 'max': 32}
    if isinstance(v, list):
        vals = [s for s in v if s != '']
        r = {'values': vals}
        if x['id'] in VALUE_BUILDS:
            only = VALUE_BUILDS[x['id']]
            if not set(only) <= set(vals) or not all(BUILD_TOKEN.match(b) for bs in only.values() for b in bs):
                raise SystemExit('VALUE_BUILDS nao bate com a lista de ' + x['id'])
            r['only'] = only
        return r
    if x['id'] == 'settings:gamma':
        return {'num': 'int', 'min': 0, 'max': 30, 'labels': GAMMA_LABELS}
    if x['id'] == 'settings:pipeline_cache_dir':
        return {'path': 'dir'}
    return None

# Nomes de tecla que o LARP aceita no controls.ini (mouse.rs parse_vk, 550-631), alem de uma letra ou
# digito e de 0xNN. Fora: "," (separa teclas) e ";" (comentario no controls.ini). none/unbound sozinhos.
KEY_NAMES = [
    'MOUSE1', 'LMB', 'LEFTMOUSE', 'MOUSE2', 'RMB', 'RIGHTMOUSE', 'MOUSE3', 'MMB', 'MOUSE4', 'XBUTTON1', 'MOUSE5', 'XBUTTON2',
    'SPACE', 'SPACEBAR', 'SHIFT', 'LSHIFT', 'LEFT_SHIFT', 'LEFTSHIFT', 'RSHIFT', 'RIGHT_SHIFT', 'RIGHTSHIFT',
    'CTRL', 'CONTROL', 'LCTRL', 'LCONTROL', 'LEFT_CTRL', 'LEFTCTRL', 'RCTRL', 'RCONTROL', 'RIGHT_CTRL', 'RIGHTCTRL',
    'ALT', 'MENU', 'LALT', 'LMENU', 'LEFT_ALT', 'LEFTALT', 'RALT', 'RMENU', 'RIGHT_ALT', 'RIGHTALT',
    'TAB', 'ENTER', 'RETURN', 'ESC', 'ESCAPE', 'BACKSPACE', 'BACK',
    'UP', 'ARROW_UP', 'DOWN', 'ARROW_DOWN', 'LEFT', 'ARROW_LEFT', 'RIGHT', 'ARROW_RIGHT',
    'CAPSLOCK', 'CAPS', 'INSERT', 'INS', 'DELETE', 'DEL', 'HOME', 'END', 'PAGEUP', 'PGUP', 'PAGEDOWN', 'PGDN',
] + ['F%d' % n for n in range(1, 13)] + [p + str(n) for n in range(10) for p in ('NUM', 'NUMPAD')] + [
    'NUMMULTIPLY', 'NUMPADMULTIPLY', 'NUM*', 'NUMADD', 'NUMPADADD', 'NUMPLUS', 'NUM+',
    'NUMSUBTRACT', 'NUMPADSUBTRACT', 'NUMMINUS', 'NUM-', 'NUMDECIMAL', 'NUMPADDECIMAL', 'NUM.', 'NUMDIVIDE', 'NUMPADDIVIDE', 'NUM/',
    'MINUS', '-', 'EQUALS', 'PLUS', '=', 'COMMA', 'PERIOD', 'DOT', '.', 'SLASH', '/', 'SEMICOLON',
    'LBRACKET', '[', 'RBRACKET', ']', 'BACKSLASH', '\\', 'GRAVE', 'TILDE', '`', 'QUOTE', "'",
]
assert len(KEY_NAMES) == len(set(KEY_NAMES))

# "reduz grafico" so pelo efeito na imagem (impacto de qualidade); do risco, so o aviso explicito
# "abaixa graficos" (uma palavra como "piora" no frame time nao e reducao de grafico).
LOWER_Q = re.compile(r'PIORA|abaixar = pior|borrad|serrilh|menos detalhe|abaixa graficos', re.I)
LOWER_RISK = re.compile(r'abaixa graficos', re.I)
out = []
hidden = []
groups = cat['groups']
for x in cat['options']:
    i = x['id']
    if x.get('hidden'):
        # fica no catalogo (com o motivo), mas nao aparece nem e gravavel: sem leitor no LARP 1.3.0
        # ou so em build de diagnostico/teste
        if not x.get('hidden_reason'):
            raise SystemExit('hidden sem motivo: ' + i)
        hidden.append(i)
        continue
    t = tr[i]
    o = {'id': i, 'g': groups.index(x['group']), 'src': x['source'], 'key': x['key'], 'env': x['env'],
         'label': {'pt': t['label_pt'], 'en': t['label_en']}, 'desc': {'pt': t['desc_pt'], 'en': t['desc_en']},
         'def': {'pt': t['default_pt'], 'en': t['default_en']}, 'ui': x['ui'], 'apply': sh(x['apply']), 'gpu': sh(x['gpu']),
         'f10': sh(x['f10']), 'prec': sh(x['precedence']),
         'impact': {k: sh(x['impact'][k]) for k in ('quality', 'performance', 'latency')}}
    if t.get('conflicts_pt'):
        o['conf'] = {'pt': t['conflicts_pt'], 'en': t['conflicts_en']}
    if t.get('risk_pt'):
        o['risk'] = {'pt': t['risk_pt'], 'en': t['risk_en']}
    o['restart'] = x['apply'].startswith('proxima abertura') or x['apply'].startswith('abertura')
    o['nvidia'] = 'NVIDIA' in x['gpu'] or 'RTX' in x['gpu']
    # so placas AMD (Anti-Lag 2): a tela marca "so AMD" nas outras e "nao disponivel" vira o contrario
    if x['gpu'].startswith('AMD'):
        o['amd'] = True
    o['latency'] = x['impact']['latency'] != 'nenhum'
    o['lowers'] = bool(LOWER_Q.search(x['impact']['quality'])) or bool(LOWER_RISK.search(x['risk']))
    if x.get('native_only'):
        # so na build nativa do kit (fork com XeSS): a tela mostra e o backend grava so com ela instalada
        o['native'] = True
    if x.get('builds'):
        if not x['builds'] or not all(BUILD_TOKEN.match(b) for b in x['builds']):
            raise SystemExit('build desconhecida em %s: %r' % (i, x['builds']))
        if ('rc4' not in x['builds']) != bool(x.get('native_only')):
            # uma opcao de etapa nativa e so da build nativa; uma do rc.4 roda no rc.4 oficial
            raise SystemExit('builds e native_only nao batem em %s' % i)
        o['builds'] = list(x['builds'])
    if x.get('notBuilds'):
        # builds que NAO leem, mesmo de pe sobre uma de `builds` (a etapa V, base nova do motor)
        if not all(BUILD_TOKEN.match(b) for b in x['notBuilds']):
            raise SystemExit('build desconhecida em notBuilds de %s: %r' % (i, x['notBuilds']))
        o['notBuilds'] = list(x['notBuilds'])
    if t.get('native_pt'):
        o['nativeNote'] = {'pt': t['native_pt'], 'en': t['native_en']}
    o['section'] = 'dev' if x['developer'] else ('experimental' if x.get('experimental') else 'main')
    if i in PROMOTE:
        p = PROMOTE[i]
        o['g'] = p['g']; o['section'] = 'main'; o['impact'] = p['impact']; o['lowers'] = p['lowers']; o['latency'] = p['latency']
    # acesso
    note = None
    if x['developer']:
        acc = 'dev'
    elif i in FREE_PROFILE:
        # do perfil, mas a tela tambem escolhe item a item (o perfil so preenche o ponto de partida)
        acc = 'write'; o['store'] = 'settings'; o['section_ini'] = 'picture'
        o['rule'] = {'values': [s.split(' ')[0] for s in x['values'] if s != '']}
    elif x['owner'] == 'profile':
        acc = 'profile'
    elif i in KIT_LINK:
        acc = 'kit'; o['link'] = KIT_LINK[i]
        if i in KIT_FREE:
            o['rule'] = rule_of(x); o['store'] = 'settings'; o['section_ini'] = 'picture'
    elif i in INFO:
        acc = 'info'; note = INFO[i]
    elif x['source'] in ('hotkey',) or i in ('cli:config', 'cli:zip-logs'):
        acc = 'info'
    elif x['source'] == 'env' and x['key'] in ENV_FIXED:
        acc = 'fixed'; note = ENV_FIXED[x['key']]
    elif x['source'] == 'launch.ps1' and i == 'launch:-Intro':
        acc = 'write'; o['store'] = 'intro'; o['rule'] = {'values': ['0', '1']}
    else:
        r = rule_of(x)
        if r is None:
            raise SystemExit('sem regra: ' + i)
        acc = 'write'; o['rule'] = r
        o['store'] = {'settings.ini': 'settings', 'menu_style.ini': 'menu', 'controls.ini': 'controls', 'options.ini': 'options', 'env': 'env'}[x['source']]
        if i in ('menu:prompts', 'menu:ds_triggers'):
            # bin\launch.ps1 define LARP_PROMPTS / LARP_DS_TRIGGERS, que vencem o menu_style.ini (run.rs menu_choices):
            # so a variavel, aplicada depois dela pelo medir.ps1 -Extra, muda o valor.
            o['store'] = 'env'; o['envName'] = 'LARP_PROMPTS' if i == 'menu:prompts' else 'LARP_DS_TRIGGERS'
            note = ('bin\\launch.ps1 define %s, que vence a linha do menu_style.ini (F10). O launcher aplica a escolha como variável na abertura.' % o['envName'],
                    'bin\\launch.ps1 sets %s, which wins over the menu_style.ini (F10) line. The launcher applies the choice as a variable at start.' % o['envName'])
        if x['source'] == 'settings.ini':
            o['section_ini'] = 'layer' if i in ('settings:pipeline_cache_dir', 'settings:keep_graphics_pipelines', 'settings:preload_threads') else ('untested' if x.get('experimental') and i not in PICTURE_EXPERIMENTAL else 'picture')
    if i == 'env:LARP_MIP_BIAS' and acc == 'write':
        # na tela: tres escolhas (Desligado = sem a variavel, Suave, Forte); o numero livre fica fora
        o['rule'] = {'values': ['auto-soft', 'auto']}
    if i in PICK:
        # a escolha "padrao" (sem a variavel = ligado no motor 0.4.7) e os valores com rotulo proprio
        if acc != 'write' or set(PICK[i]['v']) != set(o['rule'].get('values', [])):
            raise SystemExit('PICK nao bate com a regra de ' + i)
        o['pick'] = PICK[i]
    o['access'] = acc
    if note:
        o['note'] = {'pt': note[0], 'en': note[1]}
    out.append(o)

# so o numero da versao do LARP: o texto do catalogo cita a origem e a build interna, e este arquivo vai junto com o app
LARP_VERSION = re.search(r'\d+\.\d+\.\d+', cat['larp_version']).group(0)
player(out)
res = {'schema': 'larp-opcoes-ui/1', 'larp_version': LARP_VERSION,
       'groups': [{'pt': g, 'en': shared[g]['en']} for g in groups],
       'keyNames': KEY_NAMES,
       'options': out}
for s in json.dumps(res, ensure_ascii=False):
    if s in (chr(0x2014), chr(0x2013)):
        raise SystemExit('travessao no texto')
json.dump(res, open(os.path.join(HERE, 'larp-opcoes-ui.json'), 'w', encoding='utf-8', newline='\n'), ensure_ascii=False, indent=0)
import collections
print('fora da tela (hidden):', len(hidden), '| nativas:', sum(1 for o in out if o.get('native')), '| por build:', sum(1 for o in out if o.get('builds')))
print(len(out), collections.Counter(o['access'] for o in out), collections.Counter(o.get('store') for o in out), collections.Counter(o['section'] for o in out))
