# ShieldSix 0.4.1

Versão de correções sobre a 0.4.0, com a build própria do ShieldSix atualizada. Quem já tem a 0.4.0 recebe a
atualização pelo próprio launcher. Saves, cache, logs e ajustes ficam como estão.

## Novidades da 0.4.1

- **Minimizar ao jogar no Início:** a opção agora fica logo abaixo do botão Jogar (continua também em Sobre).
- **Botão Jogar sem susto:** ao abrir, o botão mostra CARREGANDO até o launcher ler o estado. Acabou o "EM JOGO"
  com o jogo fechado.
- **Telas que atualizam na hora:** trocar console, qualidade, perfil, ajuste de desempenho, mods ou baixar um
  arquivo aparece na tela logo depois, sem trocar de aba.
- **RECOMENDADAS mais simples:** a janela fecha sozinha quando tudo dá certo e Desfazer não mostra mais erro quando
  não há nada para voltar.
- **Assistente do primeiro uso:** perfil recomendado já marcado, botões travados enquanto algo baixa e passo
  Controle sem informação faltando.
- **Geração de quadros XeSS com DLSS corrigida:** ela parava sozinha com o HUD no modo antigo. O padrão agora é
  interpolate.
- **XeLL funcionando de verdade:** os quadros chegam marcados em ordem e o XeLL não perde mais o efeito.
- **Menos crashes:** formatos raros de textura, falha ao escrever no console e PC sem DirectX 12 não derrubam mais o
  jogo sem explicação.
- **Densidade de pessoas de 20% a 150%:** abaixo de 100% não sobram mais carros parados sem motorista.
- **Barra de compilação nova:** em blocos, com cantos arredondados e porcentagem.
- **Suporte PlayStation dentro do kit:** o SDL 3.4.22 já vem junto, sem baixar nada.
- **Menu de mods e Lafy Music pelo catálogo da aba Mods,** com versões novas do Menu de mods e do OptiScaler.
- **Ajustes de travadas opcionais** na build, todos desligados por padrão: sem ligar nenhum, o jogo roda como antes.
- **Textos mais claros:** mensagens do kit traduzidas para o jogador, sem códigos nem termos internos.

A lista completa está no CHANGELOG do repositório.

---

**Requisitos:** processador com AVX2, placa de vídeo DirectX 12 Ultimate, Windows 10 ou 11. Traga sua própria cópia
do jogo: nada do jogo vem no ShieldSix. Otimizada para placas NVIDIA; roda em AMD e Intel Arc.

**Achou um problema?** Abra uma issue no GitHub do ShieldSix com o que aconteceu e anexe os logs (Sobre > Abrir >
Logs).

---

**English below.**

# ShieldSix 0.4.1

A fix release on top of 0.4.0, with an updated ShieldSix build. If you have 0.4.0, the launcher updates itself.
Saves, cache, logs and settings stay as they are.

## What's new in 0.4.1

- **Minimize when playing on Home:** the option now sits right under the Play button (it is still in About too).
- **No more false alarm on Play:** on start the button shows LOADING until the launcher reads the state. No more
  "IN GAME" with the game closed.
- **Screens that update at once:** changing console, quality, profile, performance tweak, mods or downloading a file
  shows up right away, without switching tabs.
- **Simpler RECOMMENDED:** the window closes by itself when everything works, and Undo no longer shows an error when
  there is nothing to bring back.
- **First-run wizard:** recommended profile already selected, buttons locked while something downloads and a
  Controller step with nothing missing.
- **XeSS frame generation with DLSS fixed:** it stopped by itself with the HUD in the old mode. The default is now
  interpolate.
- **XeLL really working:** frames arrive marked in order and XeLL no longer loses its effect.
- **Fewer crashes:** rare texture formats, a failed console write and a PC without DirectX 12 no longer bring the
  game down without an explanation.
- **Crowd density from 20% to 150%:** below 100% there are no more parked cars left without a driver.
- **New compile bar:** in blocks, with rounded corners and a percentage.
- **PlayStation support inside the kit:** SDL 3.4.22 comes with it, nothing to download.
- **Mods menu and Lafy Music from the catalog in the Mods tab,** with new versions of the Mods menu and OptiScaler.
- **Optional hitch tweaks** in the build, all off by default: with none of them on, the game runs as before.
- **Clearer texts:** kit messages translated for players, without codes or internal terms.

The full list is in the repository's CHANGELOG.

---

**Requirements:** processor with AVX2, DirectX 12 Ultimate graphics card, Windows 10 or 11. Bring your own copy of
the game: nothing from the game ships with ShieldSix. Optimised for NVIDIA cards; runs on AMD and Intel Arc.

**Found a problem?** Open an issue on the ShieldSix GitHub with what happened and attach the logs (About > Open >
Logs).
