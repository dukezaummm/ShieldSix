# ShieldSix

Launcher que **já traz a sua própria build do jogo embutida** (a build do ShieldSix). Você instala o ShieldSix e
aponta a sua cópia do jogo; nada mais. Ele abre o jogo com o perfil certo para a sua placa de vídeo, mede o
desempenho de cada sessão e cuida dos componentes de imagem (XeSS, XeLL, DLSS, OptiScaler) e dos mods opcionais,
que também vêm dentro do instalador.

## O que ele faz

- **Escolhe por você.** Lê a sua placa de vídeo, a memória da placa e a RAM e recomenda o perfil, o heap de shaders
  e o console certos para o seu PC. Um clique em **Aplicar recomendadas** e pronto.
- **Qualidade ultra otimizada.** Um botão sobe as opções de imagem de uma vez, deixando só o que pesa demais um
  nível abaixo de ultra. Dá para desfazer com outro clique.
- **Visual do seu jeito.** Seletor **Bonito**, **Equilibrado** ou **Rápido**, que ajusta detalhe, nitidez e
  upscaler juntos.
- **Ajustes automáticos por placa.** O que depende do hardware o launcher liga sozinho a cada abertura, e a tela
  Opções mostra cada um marcado como **Automático**.
- **Sem travadas de shader.** Os shaders do mundo são preparados na tela de carregamento, e **Preparar shaders**
  compila tudo sem entrar no jogo (ótimo depois de atualizar o driver).
- **Desempenho medido de verdade.** Cada sessão vira um relatório com FPS médio, 1% low, travadas, latência e
  memória da placa, lido do próprio jogo. Compare sessões e testes lado a lado.
- **Cofre e backups.** Guarda uma cópia dos seus ajustes para restaurar em outro PC, e todo arquivo trocado fica
  guardado antes.
- **Tudo dentro do instalador.** Componentes de imagem (XeSS, XeLL, DLSS, OptiScaler) e mods opcionais vêm junto,
  conferidos por SHA-256. Remover um mod devolve a pasta do jogo como estava.
- **Atualização assinada.** O launcher avisa da versão nova e confere a assinatura do download antes de instalar.
- **Privacidade.** Relatório de bug e feedback só saem quando você clica em enviar, sem seu nome nem suas pastas. O
  relatório de erro do jogo também não leva nada disso e pode ser desligado na tela Sobre.
- **Versão portátil.** Um zip para usar sem instalar, com os mesmos recursos.

## Telas

**Início:** um botão para jogar, com o perfil e a placa reconhecidos.

![Tela inicial com o botão Jogar](docs/telas/inicio.png)

**Tecnologias:** perfis de imagem, geração de quadros e latência, com o recomendado para a sua placa em destaque.

![Tela Tecnologias com os perfis](docs/telas/tecnologias.png)

**Opções do jogo:** a seção Qualidade com o seletor Visual e o botão Qualidade ultra.

![Opções do jogo na seção Qualidade](docs/telas/opcoes-qualidade.png)

**Desempenho:** o relatório de cada sessão, com FPS ao longo da partida, travadas e latência.

![Relatório de desempenho de uma sessão](docs/telas/desempenho.png)

**Testes:** compara opções no seu processador e aponta a vencedora com os seus números.

![Tela Testes com a comparação entre opções](docs/telas/testes.png)

**Kit:** ferramentas de diagnóstico, Preparar shaders e o cofre dos seus ajustes.

![Tela Kit com ferramentas e cofre](docs/telas/kit-ferramentas.png)

**Mods:** instale, atualize ou remova com um clique.

![Tela Mods com o catálogo](docs/telas/mods.png)

## Em breve

O launcher vai ler o registro de cada sessão e se ajustar sozinho ao seu PC, preparar os shaders sozinho e medir
cada versão.

## Requisitos

- Windows 10 ou 11, 64 bits (x64).
- Microsoft Edge WebView2 Runtime (já vem no Windows 11; o instalador instala sozinho se faltar).
- Processador com x86-64-v3 (AVX2, FMA, BMI2): a build do ShieldSix é compilada para ele.
- A sua própria cópia do jogo instalada (a pasta com `game_scarlett_master.exe`). O ShieldSix não inclui nem baixa o
  jogo.
- Internet na primeira execução, para baixar (com o seu consentimento) as DLLs da Microsoft, NVIDIA, AMD e Intel que
  a build carrega e que o ShieldSix não redistribui.

## Instalação

1. Baixe o instalador `ShieldSix_<versão>_x64-setup.exe` na página de
   [Releases](https://github.com/dukezaummm/ShieldSix/releases).
2. (Recomendado) Confira o SHA-256 publicado nas notas da versão:

   ```powershell
   Get-FileHash .\ShieldSix_<versão>_x64-setup.exe -Algorithm SHA256
   ```

3. Abra o instalador. A instalação é só para o seu usuário (não pede administrador).
4. A build do ShieldSix já vem no instalador e fica na pasta onde o ShieldSix foi instalado (padrão
   `%LOCALAPPDATA%\ShieldSix`, subpasta `game`, com saves, cache e logs ao lado). Na primeira abertura o launcher a
   põe no lugar sozinho. O assistente acha a sua cópia do jogo, confere o processador, baixa as DLLs de terceiros
   (com consentimento), ajusta o heap da NVIDIA e oferece trazer saves e cache de outra instalação (a pasta antiga só
   é lida, nada nela é apagado).
5. Desinstalar o ShieldSix apaga só os arquivos da build e do programa: saves, cache, logs e ajustes ficam.

### Versão portátil (zip)

A mesma release traz `ShieldSix_<versão>_x64-portatil.zip` (com o `.sha256` ao lado), para usar sem instalar:

1. Extraia o zip numa pasta própria, fora de Arquivos de Programas (por exemplo `C:\Jogos\ShieldSix`).
2. Abra o `shieldsix.exe`. Precisa do WebView2 do Windows (já vem no Windows 11; no Windows 10, instale o Microsoft
   Edge WebView2 Runtime se o launcher não abrir).
3. A build do jogo fica na subpasta `game`, ao lado do `shieldsix.exe`; os ajustes ficam em
   `%LOCALAPPDATA%\ShieldSix`, como na versão instalada.
4. Para atualizar, o launcher avisa da versão nova e abre a página de download: baixe o zip novo e extraia por cima
   da mesma pasta. O arquivo `portatil.txt` é o que marca a cópia como portátil: não apague.

### Aviso do SmartScreen

O instalador ainda não é assinado, então o Windows pode mostrar "O Windows protegeu o computador". Se o SHA-256
conferiu, clique em **Mais informações** e depois em **Executar assim mesmo**.

## Compilar a partir do código

Pré-requisitos: Node.js 20+, Rust (stable, alvo `x86_64-pc-windows-msvc`), Visual Studio Build Tools (C++) e os
[pré-requisitos do Tauri 2](https://v2.tauri.app/start/prerequisites/).

```powershell
git clone https://github.com/dukezaummm/ShieldSix.git
cd ShieldSix
npm ci
npm run tauri build
```

O instalador sai em `src-tauri\target\release\bundle\nsis\`. A build do jogo e os componentes que vão dentro do
instalador (em `src-tauri\resources\`, não versionados) são gerados pelos scripts em `scripts\`. Sem eles o launcher
compila do mesmo jeito, só que sem a build e os componentes embutidos.

Testes:

```powershell
cd src-tauri
cargo test --lib
cargo clippy --all-targets -- -D warnings
```

## Licença

O código do ShieldSix é software livre sob a **GNU General Public License v3.0 ou posterior**
(`GPL-3.0-or-later`). Texto completo em [LICENSE](LICENSE).

A build que vem junto é uma build própria baseada em projetos GPL-3.0 de código aberto, não uma build oficial: a
pasta da build traz `NOTICE.txt`, `LICENSES\` (GPL-3.0 e avisos de terceiros), `SOURCE.txt` (oferta do código-fonte)
e `source\changes.diff` (a mudança completa sobre o código original). As DLLs de terceiros não são redistribuídas: o
launcher baixa cada uma do site do fabricante, conferida por SHA-256 e assinatura, e registra versão, origem e hash.

Créditos e licenças de terceiros: tela Sobre do launcher e [THIRD_PARTY.md](THIRD_PARTY.md).

Histórico de versões: [CHANGELOG.md](CHANGELOG.md).
