# Componentes de terceiros

O código do ShieldSix está sob GPL-3.0-or-later (ver `LICENSE`). Os componentes abaixo têm licenças próprias.
Créditos completos também na tela Sobre do launcher.

## Build do jogo

O instalador traz uma build própria do ShieldSix, baseada em projetos GPL-3.0 de código aberto (não é uma build
oficial). Ela é distribuída sob GPL-3.0; créditos completos na tela Sobre e no `NOTICE.txt` da build. A pasta da
build traz `NOTICE.txt`, `LICENSES\` (GPL-3.0 e avisos de terceiros), `SOURCE.txt` (oferta do código-fonte) e
`source\changes.diff` (a mudança completa sobre o código original).

O ShieldSix não inclui nem baixa o jogo: cada usuário precisa da própria cópia.

## Componentes que vêm dentro do instalador

Os mods opcionais vão com os textos completos das licenças na pasta indicada. O OptiScaler vai dentro do instalador (no kit); o Menu de mods (Kerosene, ViceHook, NativeDB) e a rádio Lafy Music, desde a 0.4.1, vêm só do catálogo de mods (zip da release no GitHub, baixado pelo launcher para `Mods/<id>/`), com as licenças dentro do zip.

| Componente | Versão | Licença | Onde fica | Origem |
|---|---|---|---|---|
| OptiScaler (`OptiScaler.dll`), mod `optiscaler` (perfil 9) | 0.9.5-final (90d9568) | GPL-3.0 | `Mods/optiscaler/licenses/OptiScaler-GPL-3.0.txt`, fonte correspondente em `Mods/optiscaler/licenses/SOURCE.txt` | https://github.com/optiscaler/OptiScaler/tree/v0.9.5 |
| FidelityFX SDK (código FSR compilado no OptiScaler) | do OptiScaler 0.9.5 | MIT | `Mods/optiscaler/licenses/FidelityFX_v1_LICENSE.md` | release do OptiScaler 0.9.5 |
| Intel XeSS-FG e XeLL que acompanham o OptiScaler (`libxess_fg.dll`, `libxell.dll`) | do release do OptiScaler 0.9.5 | Intel Simplified Software License | `Mods/optiscaler/licenses/XeSS_LICENSE.txt` | release do OptiScaler 0.9.5 |
| fakenvapi (`fakenvapi.dll`, `fakenvapi.ini`) | 1.4.1 | MIT | `Mods/optiscaler/licenses/fakenvapi-MIT.txt` | https://github.com/FakeMichau/fakenvapi |
| Kerosene (mod `menu`) | 0.10.1-ss1 | MIT | `Mods/menu/licenses/Kerosene-LICENSE.txt`, `Mods/menu/licenses/THIRD-PARTY.txt` | https://github.com/ACDevkit/Kerosene |
| ViceHook (`ViceHook.dll`, loader `xinput1_4.dll`) | 0.3.2 + suporte ao ShieldSix | MIT | `Mods/menu/licenses/ViceHook-LICENSE.txt`, `Mods/menu/licenses/ViceHook-NOTICE.md` | https://github.com/ACDevkit/vicehook |
| NativeDB do ScriptHook (nomes de natives compilados no Kerosene) | n/a | CC BY 4.0 | `Mods/menu/licenses/THIRD-PARTY.txt` | https://github.com/modpapi/scripthook-vi |
| Rádio Lafy Music (mod `lafy`) | conforme o pacote do mod | sem licença declarada no repositório; uso autorizado pelo autor (used with the author's permission) | `Mods/lafy/` | https://github.com/kunaiss (base de kunaiss, com mastersword64) |

Créditos adicionais do Kerosene estão em `Mods/menu/licenses/THIRD-PARTY.txt`.

## Arquivos baixados pelo launcher (não redistribuídos)

O ShieldSix **não redistribui** as DLLs abaixo. Com o seu consentimento, o launcher baixa cada uma do site ou do
repositório do fabricante, confere SHA-256 e assinatura, nunca grava por cima de um arquivo existente e registra
versão, origem e hash. Cada uma segue a licença do fabricante.

| Componente | Licença | Origem |
|---|---|---|
| Intel XeSS SDK (`libxess.dll`, `libxess_fg.dll`, `libxell.dll`) | Intel Simplified Software License | https://github.com/intel/xess (v3.0.2) |
| NVIDIA DLSS (`nvngx_dlss.dll`, `nvngx_dlssd.dll`, `nvngx_dlssg.dll`) | NVIDIA DLSS SDK License | https://github.com/NVIDIA/DLSS |
| NVIDIA Streamline (opcional) | licença da NVIDIA que acompanha o SDK | https://github.com/NVIDIA-RTX/Streamline (v2.14.16) |
| AMD FidelityFX (DLLs assinadas) | MIT | https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK |
| DirectX Agility SDK | Microsoft | https://www.nuget.org/packages/Microsoft.Direct3D.D3D12 |
| MFG Unlocker (opcional) | MIT | https://github.com/dashdogy/MFG-Unlocker (v1.7.3) |
| SDL3 (opcional, controle PlayStation) | Zlib | https://github.com/libsdl-org/SDL (3.4.22) |

## Dependências do launcher

O código do launcher usa Tauri 2, React e as bibliotecas listadas em `package.json` e `src-tauri/Cargo.toml`, cada
uma sob a sua própria licença (em geral MIT e/ou Apache-2.0).
