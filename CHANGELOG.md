# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/). Versões seguem
[SemVer](https://semver.org/lang/pt-BR/).

## [0.4.1] - 2026-12-12

Versão de correções sobre a 0.4.0, com a build própria do ShieldSix atualizada. Os fundos do launcher, o seletor de
fundo em Sobre e a splash continuam como na 0.4.0.

### Corrigido

- **Botão Jogar:** não mostra mais "EM JOGO" ao abrir o launcher com o jogo fechado. O jogo aberto por fora aparece
  como "EM JOGO" em poucos segundos e volta para JOGAR quando fecha.
- **Telas que atualizam na hora:** console, qualidade, perfil, ajuste de desempenho, memória de streaming, mods,
  componentes, Cofre e downloads mostram o valor novo logo depois da mudança, sem trocar de aba. Uma resposta antiga
  não passa mais por cima de uma nova.
- **Perfis:** enquanto a lista ainda não foi lida, a tela mostra "Lendo os perfis..." em vez de todos
  "Indisponível"; se o kit não responder, diz isso e oferece "Tentar de novo". Perfis indisponíveis dizem o motivo
  em linguagem de jogador (por exemplo "Precisa de placa RTX 40 ou mais nova"). A confirmação do perfil fica
  ocupada até terminar, sem aplicar duas vezes, e trocar de pasta não deixa a lista da pasta antiga na tela.
- **RECOMENDADAS:** a janela do Aplicar fecha sozinha ao terminar com sucesso; com falha, fica aberta com o motivo
  de cada item. Desfazer não mostra mais aviso vermelho quando não há nada para voltar e guarda só os itens que
  falharam. Aplicar duas vezes seguidas volta ao valor original no Desfazer.
- **Assistente do primeiro uso:** o perfil recomendado aparece marcado assim que o kit responde; Voltar,
  "Configurar depois" e Enter ficam travados (e com cara de travados) enquanto algo baixa ou é aplicado; o passo
  Controle não mostra mais "Origem: -", "SDL3 3" nem um pedido falso para reinstalar; mensagens sem caminhos de pasta
  e no idioma da tela.
- **Downloads:** Baixar fica travado enquanto outro download ou uma ação do kit roda e mostra "Baixando" quando o
  download segue em segundo plano. O botão Baixar aparece também quando o perfil só precisa do arquivo do DLSS, do
  FSR ou do par da Intel.
- **Atualizações:** tela no padrão do app, com uma versão só ("Build ShieldSix" com a versão do app) e Arquivos de
  terceiros em lista, com progresso de cada um. Se a busca por versão nova do launcher falhar, aparece um aviso
  neutro ("Não deu para verificar agora") em vez de erro.
- **Cofre:** restaurar vale só para a pasta da build que veio com o ShieldSix. Saiu a escolha de pasta, a
  restauração não troca mais a pasta do jogo no launcher e não reinstala arquivos: traz de volta o perfil salvo, os
  ajustes fora do perfil (só depois de você confirmar) e oferece o heap do driver.
- **Kit:** se prepara sozinho na pasta do ShieldSix e, se não conseguir, avisa de forma discreta e tenta de novo na
  próxima ação; espera a ação anterior terminar em vez de recusar a seguinte; atualizar o kit volta ao estado
  anterior se algo falhar e limpa as sobras na pasta do jogo; uma ação que travar para sozinha depois de um tempo,
  com aviso.
- **Saves:** desfazer a cópia de saves de outra instalação não esconde mais os originais quando repetido. Saves de
  outras instalações aparecem como "Outra build".
- **Estabilidade do launcher:** Jogar não abre enquanto o cache está sendo copiado; limpar o cache funciona quando
  ele está em outro disco; menos leituras repetidas e gráficos ao vivo com limite de memória.
- **Opções:** o HUD da geração de quadros XeSS usa "interpolate" como padrão; densidade de pessoas de 20% a 150%;
  dicas e avisos sem nomes de variáveis.
- **Textos:** mensagens do kit e do sistema traduzidas para o jogador, sem códigos de saída nem nomes de comando;
  telas sem termos internos; notas de compatibilidade dos mods dizem "Feito para a versão"; mods sem nome de projeto
  de origem fora do Sobre; ficha do menu de mods sem dados de bastidor.
- **Sobre:** créditos com uma frase de abertura curta e o motivo certo da recomendação em placas Intel e AMD.
- **Código-fonte:** arquivos embutidos no programa sempre com fim de linha LF, também em clones com `autocrlf`.
- **Documentos:** README, THIRD_PARTY e este histórico revistos; THIRD_PARTY corrigido (as DLLs da Intel e da
  NVIDIA são baixadas do fabricante, não redistribuídas).

### Novo

- **Topo da janela:** o nome ao lado do ícone agora é "Shield".
- **Minimizar ao jogar no Início:** a opção, que só existia em Sobre, aparece também logo abaixo do botão Jogar. As
  duas mexem na mesma preferência, e a caixa some com o jogo aberto.
- **Botão CARREGANDO:** enquanto o launcher ainda lê o estado na abertura, o botão Jogar mostra CARREGANDO, nunca
  JOGAR nem EM JOGO antes da hora.

### Build do jogo

- **Geração de quadros XeSS com DLSS:** a geração parava com o HUD em modo composite, porque o caminho com DLSS não
  entrega a imagem sem HUD que esse modo exige. O padrão passa a ser interpolate; quem escolher composite e a imagem
  não chegar tem a geração desligada pelo resto da sessão, com um aviso no log, em vez de pausas repetidas.
- **XeLL:** cada quadro apresentado recebe a sua marcação em ordem, também depois de a janela ser recriada. Acabaram
  as marcações recusadas que tiravam o efeito do XeLL.
- **Crashes:** formatos raros de textura e linhas de textura ilegíveis não derrubam mais o jogo; uma falha ao
  escrever no console não fecha o jogo e o registro do crash sai primeiro; PC sem DirectX 12 disponível fecha na
  hora pedindo um driver novo; respostas do cache de pipelines do driver protegidas; o relatório de falha só sugere
  o heap NVIDIA quando ele é a causa provável.
- **População:** densidade de pessoas abaixo de 100% não deixa mais carros parados sem motorista. O limite de
  pedestres fica o do jogo e só a quantidade de pessoas que aparecem segue a opção. Faixa de 20% a 150% (0% e 10%
  saíram; valores menores viram 20%), também nos 11 idiomas do F10. Em 100%, o padrão, nada muda.
- **Distância de desenho:** segue os valores de distância do próprio jogo; só muda algo com a opção diferente de
  100%.
- **Barra de compilação nova:** 20 blocos, cantos arredondados e porcentagem ao lado da contagem.
- **Ajustes de travadas opcionais, todos desligados por padrão:** orçamento de streaming pela memória da placa (até
  8 GB), espera mais leve quando a memória aperta, devolução de memória ao Windows, leitura de texturas grandes sem
  travar, divisão de trabalho em processadores Ryzen com dois CCDs e ritmo de quadros uniforme automático com a
  geração de quadros FSR. Sem ligar nenhum, o jogo roda como antes.

### Kit e pacotes

- **Suporte PlayStation (SDL 3.4.22) dentro do kit:** o passo Controle e Opções instalam sem baixar nada. Existe um
  SDL3 só, o mesmo no kit e no download opcional.
- **Menu de mods e Lafy Music pelo catálogo:** saem do kit embutido e ficam na aba Mods, com Instalar baixando do
  catálogo. Quem já tinha os dois continua com eles e recebe a atualização.
- **Catálogo de mods na 0.4.1:** Menu de mods 0.10.1-ss6 e OptiScaler 0.9.5-final.20261116-ss1, com fichas revistas.
- **Instalador:** acompanha um arquivo `.sha256` para conferir o download, e a release só vira a mais recente depois
  que todos os arquivos sobem.

## [0.4.0] - 2026-12-12

Primeira release publicada. Launcher 0.4.0 com a **própria build** do ShieldSix embutida, com XeSS-SR, XeSS-FG e
XeLL nativos e o visual ShieldSix nos menus do jogo. Código sob GPL-3.0-or-later.

> **Cache na primeira abertura:** os shaders são preparados de novo uma vez e o manifesto de pipelines é refeito uma
> vez; as texturas ficam.

### Build do ShieldSix

- **XeSS e upscaling:** XeSS-SR, XeSS-FG 2x e XeLL nativos; o XeSS-FG se afasta sozinho com OptiScaler, Streamline
  ou MFG Unlocker; interface sem borrão com geração de quadros (HUD-less); o XeSS-FG volta sozinho depois de uma
  falha; pré-exposição para o XeSS-SR e máscara reativa para o DLSS (desligadas); Series S responde Native como
  Quality e o F10 pula Native.
- **Shaders:** várias correções no tradutor de shaders (sombras do sol sem quadrados, nuvens 3D, sombras locais de
  RT completas, nada de mundo preto quando uma substituição é recusada); contornos roxos nos decalques corrigidos;
  cascata de sombras estável; substituições extras opcionais (desligadas).
- **Ray tracing:** barreiras e ordem entre filas corrigidas; opções de desempenho extras (desligadas).
- **Memória e streaming:** VRAM devolvida quando o jogo libera texturas; foto do celular do jogo não sai preta; céu e
  neblina sem quadrados; leituras, heaps e cópias mais robustos; opções de ajuste fino de memória (desligadas).
- **CPU, ritmo e pipelines:** ritmo de quadros mais estável; freio de memória na compilação de shaders; cache de
  pipelines salvo ao sair; menos travas e barreiras repetidas; opções de prioridade (desligadas).
- **Áudio:** leitura de áudio mais leve; opções de áudio fora da thread do jogo (desligadas).
- **Tela, controle e F10:** V-Sync sem tearing; resoluções 1600x900 e 21:9/32:9; gamma de 1.60 a 3.20; 20 FPS no
  F10; idioma do jogo; sem limite de giro; vinheta de mira; Alt+Enter com DPI por monitor; dois controles
  PlayStation mantêm a vibração; cursor do mapa com controle; tela acordada com DualShock 4.
- **Diagnóstico:** relatório automático depois de falha da placa de vídeo; crash log com a dica do heap NVIDIA;
  capturas F7; linhas de CPU no F9.
- **Estabilidade:** fechar a janela encerra o jogo; sem janela branca; Visual C++ antigo não derruba; saves,
  DirectStorage e carregamento mais robustos.
- **Visual ShieldSix na build:** menu F10 (novo e clássico) e faixa de compilação em preto, branco e ciano
  `#00D3F3`; título "ShieldSix - Whatever It Takes"; textos dos menus nos 11 idiomas; export
  `shieldsix-settings-export.ini`; logs em `shieldsix-logs-*.zip`.

### Alterado: build própria

- O ShieldSix traz a **própria build** já no instalador: ela fica na pasta onde o ShieldSix foi instalado (subpasta
  `game`, ao lado de saves, cache e logs). Não há pasta para escolher nem preparar; na primeira abertura o launcher a
  põe no lugar sozinho (linha de progresso). Você só aponta a sua cópia do jogo. A troca é conferida por SHA-256,
  nunca toca saves, cache, logs nem ajustes e nunca acontece com o jogo aberto.
- Desinstalar apaga só os arquivos da build: saves, cache, logs e ajustes ficam. Em Avançado (opcional), o cache pode
  ir para outro disco e voltar.
- Arquivos de terceiros (Agility, DLSS, FidelityFX, XeSS; opcionais Streamline, MFG Unlocker, SDL3) baixados com
  consentimento do site de cada fabricante, com SHA-256 e assinatura conferidos, nunca por cima de arquivo existente,
  e registrados com versão e origem.
- Configuração inicial nova (pasta do jogo, processador, arquivos, heap NVIDIA, trazer saves e cache, perfil);
  Atualizações só com launcher, build e mods; quem usava outra instalação pode trazer saves e cache (a pasta antiga
  só é lida, nada é apagado).
- Kit: a tela mostra a build em uso, sem trocas de versão.
- Licenças, `NOTICE.txt`, `SOURCE.txt` e `changes.diff` vão com a build.

### Adicionado (launcher)

- Passo **Controle** no primeiro uso: busca animada, detecção do controle (Sony, Microsoft, genérico), oferta do SDL3
  para PlayStation com versão, origem, SHA-256, cópia antes e Desfazer; Pular; funciona sem controle.
- **Essenciais** no topo de Opções e Tecnologias (resolução, janela, upscaler, qualidade, FPS); a qualidade muda sem
  trocar de tecnologia.
- **Aplicar RECOMENDADAS** (placa, VRAM, processador, memória, ReBAR; perfil, qualidade, Series S/X, streaming,
  heap; geração de quadros só se a placa suportar), com a comparação atual e recomendado e Desfazer.
- Opções novas da build no catálogo (nitidez das texturas, aviso de compilação, gamma, resoluções novas).
- SDL3 posto sozinho para controle PlayStation; copiar saves e ajustes de outra instalação; cartão de erro no Início;
  versão do pacote em Componentes; tutorial do OptiScaler; Copiar no Log.
- PC Setup: detecta remapeador de controle aberto, arquivos do jogo faltando e exe só na nuvem ou menor que 1 MB;
  dicas para os erros 1455/1450 e 0x887E0003.
- Instalador com os componentes embutidos (SHA-256 conferido); assistente de primeiro uso; interface em PT-BR e
  inglês.
- Tecnologias (perfis, só o que a placa roda; Series S/X por VRAM; Intel XeSS 2x em um clique), Desempenho (gráficos
  por sessão, comparação com coroa, PDF/Markdown), Testes guiados, Opções do jogo (backup do valor anterior,
  restaurar padrão, FPS 1 a 1000, preset Qualidade ultra com desfazer em grupo), Mods, Componentes (versão e SHA-256
  das DLLs), PC Setup (Windows, driver, Visual C++ e WebView2 oficiais da Microsoft).
- Kit: juntar logs para suporte e limpar cache de shaders; backup automático dos saves ao jogar; checagem de memória
  ao jogar.

### Alterado

- Atualizações mostra o launcher, a build e os mods.

### Removido

- Um mod opcional antigo.
- Troca e download de outras versões da build; histórico de releases; preferência "Baixar estáveis sozinho"
  (configurações antigas continuam abrindo).

### Corrigido

- PC Setup com GPU duplicada, limpeza de cache com atalhos e corrida com o jogo abrindo, caminhos completos na tela,
  registro de desfazer corrompido, textos faltando em inglês.

### Conhecido

- Instalador sem assinatura digital: o SmartScreen avisa na primeira execução.
- A geração de quadros precisa de uma base de cerca de 40 fps.
