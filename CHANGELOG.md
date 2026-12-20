# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/). Versões seguem
[SemVer](https://semver.org/lang/pt-BR/).

## [0.7.0] - 2026-12-19

### Motor novo, mais FPS e mais liso

- Motor atualizado por inteiro, com base nova. No Teste de desempenho: FPS médio 26,0 para 28,6, p99 56,4 ms para 45,2 ms, pior quadro 154 ms para 66 ms.
- Bem menos engasgos na cidade e em alta velocidade, um pouco menos de memória de vídeo.

### Texturas em alta velocidade

- Dirigindo rápido, as texturas carregam mais depressa. Só age quando o FPS cai e se desliga sozinho com memória apertada.

### Menus do jogo novos

- F10 compacto em abas (Gráficos, Tela, Controles, Teclas, Avançado) e F9 com gráficos novos e mais limpos.

### Escolhas antigas limpas

- Escolhas antigas que seguravam o motor novo voltam para o padrão sozinhas, uma vez só.

### Primeira abertura

- Na primeira vez o launcher prepara os shaders de novo (alguns minutos com a tela de carregamento).

## [0.6.2] - 2026-12-18

### Teste de desempenho

- Novo "Teste de desempenho", em Testes > Teste de desempenho: mede o jogo em três trechos (parado, centro e alta velocidade). F2 marca o começo e o fim de cada trecho.
- O launcher mostra a tabela de FPS e travadas por trecho e permite comparar duas partidas.

### Registro de travadas mais claro

- O registro de travadas separa uma travada de verdade de um momento de cena mais pesada.

### Motor atualizado

- Motor atualizado, com os ajustes mais recentes.

## [0.6.1] - 2026-12-18

### Jogo mais liso

- O jogo fica mais liso: o processador dá prioridade ao jogo quando ele começa a esperar. Já vem ligado para todo mundo.

## [0.6.0] - 2026-12-18

A primeira abertura depois de atualizar demora mais na tela de carregamento: os gráficos são preparados de novo uma vez, porque o motor é novo. O card "Preparar shaders" do Início faz isso sozinho.

### Motor novo

- Motor refeito do zero sobre uma base nova e mais rápida. No PC de teste (RTX 3060), o FPS médio subiu 28% contra o motor anterior, e as travadas ficaram menores.
- O motor agora sai otimizado pelo jeito que o jogo realmente roda, o que deixa o código mais rápido nas partes mais usadas.
- O programa do jogo agora se chama `shield.exe`. Quem já tinha o ShieldSix instalado não precisa fazer nada: a instalação antiga é trocada sozinha.
- Tela de carregamento própria enquanto o jogo abre.
- Mods funcionam por completo.

### Menus dentro do jogo

- Menu **F10** novo, azul e completo, com opções novas: exposição, VSync, campo de visão, granulação do filme, reflexo de lente e esticar a imagem.
- No F10 dá para exportar, importar, usar o recomendado para o seu PC e voltar ao padrão. Os botões ganharam ícones.
- Painel **F9** com um modo simples e um modo completo.

### Ajustes automáticos por PC

- Placas com 9 GB de vídeo ou mais não têm mais limite de carregamento.
- Fim das ruas borradas e dos carros sem motorista quando você anda em alta velocidade.
- Pisos de memória próprios para placas de 6 GB e de 8 GB, para carregar o mundo sem faltar memória.
- Placas com 16 GB de vídeo ou mais usam o modo completo.

### Launcher

- Tela de Opções refeita, com abas na lateral e cartões. Opções que dependem de outra aparecem só quando fazem sentido.
- Filtro de nitidez à escolha na tela de Upscaling (NIS, RCAS ou CAS).
- Perfis de desempenho prontos e sugestão de perfil para o seu PC.
- Geração de quadros escolhida num lugar só. A do DLSS sempre passa pelo caminho certo.
- Tela inicial fixa: o botão JOGAR fica no centro e os avisos ficam no canto de cima.
- Ao fim do preparo dos gráficos, o launcher avisa "Shaders prontos. Aperte Jogar."
- O reparo de componentes não troca mais a geração de quadros que você escolheu.

## [0.5.0]

A primeira abertura depois de atualizar pode demorar mais na tela de carregamento: os gráficos são preparados de novo uma vez. O card "Preparar shaders" do Início faz isso sozinho.

### Launcher

- Quando o jogo fecha com um programa de fora dentro dele (sobreposição, gravador, mod), o launcher abre uma janela explicando qual era, o código do erro e o que fazer. Fica claro que a presença do programa não prova que ele causou o fechamento.
- Os códigos de fechamento mais comuns ganharam explicação em texto simples.
- O botão "Baixar" dos perfis que usam o MFG Unlocker agora baixa tudo o que falta, também nas placas RTX 40 e 50.
- O aviso de shaders oferece preparar os gráficos ou jogar direto. O jogo só abre ao fim da preparação pelo aviso se você escolher preparar e mantiver a janela aberta.
- A preparação dos shaders não aparece mais como "não terminou" quando terminou certo.
- O erro `0xc0000409` aparece como encerramento imediato, com acesso ao relatório.
- Em placas Radeon com até 12 GB, o launcher avisa quando o perfil Series X pode pressionar a memória de vídeo e oferece reduzir a memória de texturas para 3000 MB.
- Novo perfil **FSR + XeSS-FG nativo**, com XeLL e suporte a placas compatíveis com DP4a. Em Opções, dá para escolher FSR 4, FSR 3.1 ou deixar o driver decidir.
- **DLSS INT8** opcional para GeForce RTX 20 e 30. Baixe o pacote em Atualizações e escolha o modo em Opções. Vem desligado.

### Build do jogo

- Mais FPS: os comandos de desenho agora são traduzidos em várias threads por padrão. Se der problema no seu PC, dá para desligar em Opções.
- Descompressão dos dados do jogo e decodificação de áudio mais rápidas por padrão.
- A janela do jogo ganhou título próprio e o mesmo ícone do launcher.
- Placas NVIDIA: quando você não escolhe um preset do DLSS, o jogo usa o mais indicado para a sua placa.
- Placas AMD: correções na tradução de shaders e na otimização de índices.
- Processadores Intel: mais estabilidade no carregamento.
- Fim de uma trava que podia deixar a tela preta por cerca de 2 minutos ao carregar o mundo.
- Correções de memória: reservas de envio que se perdiam, espaços de cópia que não voltavam quando uma thread terminava e memória de texturas que parava de ser criada depois de uma falha.
- Correções na sincronização de cópias de efeitos (como a chuva) e nas entradas do DLSS.
- Correções de ray tracing em objetos sem lista de índices.
- O arraste do mapa para quando você solta o botão fora da janela.
- A vibração do DualSense volta ao reconectar o controle.
- Mudar opções de HDR ou de núcleos não obriga mais a preparar todos os gráficos de novo.

## [0.4.9] - 2026-12-14

A primeira abertura depois de atualizar demora mais na tela de carregamento: os gráficos são preparados de novo uma
vez. O card "Preparar shaders" do Início aparece de novo e faz isso sozinho (em placas AMD leva mais tempo).

### Novo

- **Diagnóstico de fechamento mais claro**: o launcher diz qual programa de fora estava dentro do jogo (OBS,
  RivaTuner, TikTok LIVE Studio, sobreposições do Discord, da Steam, da NVIDIA e da AMD, ReShade e mods) e explica o
  que fazer, em texto simples.
- O jogo anota os programas de fora que entram nele enquanto roda, e a lista vai junto no relatório de fechamento.
- Botão **Abrir uma vez sem mods** quando um mod aparece como suspeito.
- Aviso de pouca memória do Windows quando o fechamento aconteceu com a memória do sistema quase cheia.
- Aviso antes de jogar com o OBS, o RivaTuner ou o TikTok LIVE Studio abertos, sugerindo Captura de janela.
- Na tela de Opções, o que é só de AMD ganha selo próprio e o que é só de NVIDIA fica indicado.

### Build do jogo

- Placas AMD: menos fechamentos ao entrar no mundo e ao preparar os gráficos, fim de falhas de imagem em decalques,
  sombras e rostos, ray tracing mais estável no começo e depois das telas de carregamento, fim dos quadrados pretos em
  alguns efeitos.
- Placas NVIDIA: fim das sombras em blocos em algumas placas (como a RTX 5060) e correções em sombras e transparências.
- Geração de quadros mais estável: não fecha mais o jogo quando a placa de vídeo já tinha parado de responder, e o envio
  de quadros não briga mais com o desenho da cena.
- Melhor uso do processador: o trabalho de cada quadro é dividido de acordo com os núcleos do PC.
- Carregamento do mundo mais leve e memória liberada mais cedo.
- Som sem falhas em processadores com muitos núcleos e menos fechamentos ao minimizar e voltar.
- Correções de estabilidade.

### Corrigido

- O launcher não manda mais um ajuste de imagem da NVIDIA que o jogador não escolheu: o jogo decide sozinho.

## [0.4.8] - 2026-12-14

Depois de atualizar, o card "Preparar shaders" do Início aparece de novo uma vez para a versão nova.

### Corrigido

- Fim do aviso "a preparação dos shaders não terminou", que aparecia mesmo com os shaders prontos: o preparo de
  shaders agora fecha o jogo do jeito seguro.
- Quando o jogo fecha com erro durante o preparo, o launcher mostra o motivo (o código do erro) e, se os shaders já
  ficaram prontos, não pede para preparar de novo.

### Novo

- Opção **Dividir o trabalho de desenho entre os núcleos** em Opções > Desempenho e memória (desligada por padrão):
  ajuda quando o processador é o limite, como na cidade cheia ou com carro rápido. Se algo piscar ou travar, desligue.

## [0.4.7] - 2026-12-14

A primeira abertura depois de atualizar demora bem mais na tela de carregamento: os gráficos são preparados de novo
uma vez. O card "Preparar shaders" no Início faz isso sozinho, em segundo plano.

### Novo

- **Ajuste automático**: o launcher lê o registro de cada partida e ajusta a memória de vídeo e o carregamento ao seu
  PC, com contador de partidas, botão Desfazer e chave para desligar em Opções.
- **Preparar shaders sozinho** depois de atualizar, com card no Início e botão "Agora não".
- **Comparar A/B**: compara duas partidas, mostra qual rodou melhor e permite testar um ajuste.
- **Meus wallpapers** em Sobre, com as suas próprias imagens de fundo.
- **Botão Apoiar** em destaque no canto superior esquerdo.
- **Melhorias da 0.4.7** em Opções: cada novidade do jogo tem uma chave para desligar, separadas em Memória, Processador
  e placa de vídeo, e Shaders e imagem.

### Build do jogo

- **Novo contador de FPS**, simples e completo, com o escudo do ShieldSix.
- Mais FPS e menos engasgos: memória de vídeo mais bem aproveitada em placas de até 12 GB, menos trabalho do
  processador por quadro e preparo de gráficos mais esperto.
- Fim da tela escura com som ao salvar pelo menu ou abrir o mapa e o celular em placas de 6 e 8 GB.
- Fim da mancha preta piscando na fumaça.
- Controle sem botão fantasma: um botão lido como preso não vira mais tecla do teclado nem prende o menu.
- Sem partículas piscando, sem sol em poucos quadrados piscando e sem árvores tremendo.
- Teclas certas com a roda de armas aberta.
- Ritmo de quadros mais uniforme com geração de quadros.
- Menos pausas na placa de vídeo: sincronizações seguidas são unidas e cópias repetidas da profundidade da cena são
  puladas.
- Cópias de profundidade que ficavam faltando em alguns efeitos agora são feitas.
- Correções de ray tracing (reflexos e iluminação): os dados de cada atualização ficam guardados enquanto a placa
  ainda usa.
- O verificador de shaders libera a memória direito ao terminar.
- Limpeza do cache de shaders da placa NVIDIA (opção experimental) também logo depois de uma leva de gráficos novos
  durante o jogo.
- Correções de estabilidade.

### Corrigido

- Busca de atualização do launcher que parava em alguns Windows.
- Rótulos dos banners padrão.

## [0.4.6] - 2026-12-13

A primeira abertura depois de atualizar demora bem mais na tela de carregamento: os gráficos são preparados de novo
uma vez.

### Novo

- **Seletor Visual** (Bonito, Equilibrado, Rápido) e **Qualidade ultra** com alvo por opção: o pesado fica um nível
  abaixo de ultra.
- **Ajustes automáticos** por placa e memória, mostrados em Opções como "Automático".
- **Preparar shaders** em Kit > Ferramentas, sem entrar no jogo.
- **Versão portátil em zip**, com atualização pela página da release.
- **Aviso** de geração de quadros em placas de 8 GB ou menos.
- **Botão de apoio** com link e botão de suporte e bug no topo.

### Build do jogo

- Menos travadas: gráficos do mundo preparados e mantidos desde a tela de carregamento, espera curta por quadro.
- Streaming de texturas em lote (menos engasgo ao mirar e dar zoom) e memória de streaming dimensionada pela placa
  em 6 e 8 GB.
- Menos uso de processador por quadro e entrada no mundo mais rápida.
- Sombra do sol sem quadrados pretos; geração de quadros XeSS com interface fora dos quadros gerados por padrão e
  reinício em corte de câmera.
- Mouse recapturado após mapa e menu, mapa pelo controle sem prender o cursor, barra de espaço no barco, pausa com
  controle desconectado.
- Correções de estabilidade.

### Corrigido

- Texto do gamma sobreposto ao botão Qualidade ultra em Opções.

## [0.4.5] - 2026-12-13

### Novo

- **Entre na comunidade:** caixa no Início e no Sobre com botão que abre a comunidade do ShieldSix no navegador; no
  Início fecha no X até o launcher fechar.

### Build do jogo

- **Painel pequeno de FPS no visual do ShieldSix:** fundo de metal escuro, cantos arredondados e rótulos no azul do
  ShieldSix, como o painel completo. O cache de shaders continua valendo.

## [0.4.4] - 2026-12-13

### Corrigido

- **Lafy Music:** o card volta a mostrar e instalar a versão mais nova (agora 1.3.3), buscada no endereço novo do
  repositório, com a instalação conferida por SHA-256.

## [0.4.3] - 2026-12-13

Atualização rápida sobre a 0.4.2. O cache de shaders da 0.4.2 continua valendo.

### Mudado

- **Tela de carregamento ligada por padrão:** a tela nova com círculo, porcentagem e contagem aparece enquanto o jogo
  prepara os shaders no início. Desligada, volta a barra fina do topo.
- **Computação assíncrona ligada por padrão:** o compute do jogo roda numa fila própria da placa, ao lado do gráfico.
  Continua desligada sozinha em Radeon RX 6000; dá para desligar em Opções do jogo.

## [0.4.2] - 2026-12-13

Versão grande sobre a 0.4.1: launcher com assistente refeito, relatórios ao time, ajuste de Ray tracing e muitas
opções novas, e a build própria do ShieldSix atualizada. Na primeira abertura depois de atualizar, o jogo prepara os
shaders de novo (uma vez só); nas aberturas seguintes ele usa o cache normal.

### Novo

- **Ajuste Ray tracing** nos Essenciais (Opções do jogo e topo de Tecnologias) com três modos. Automático (padrão)
  segue a qualidade do upscaler: em Ultra qualidade e Qualidade fica como no console; em Equilibrado e nos modos de
  desempenho só as sombras do sol baixam, e os interiores mantêm a luz. Ligado usa os valores do console uma vez e
  depois respeita o que você mudar à mão. Desligado tira o ray tracing, com aviso de que interiores podem ficar mais
  escuros.
- **DLSS com preset K por padrão:** mais leve que o M. O M e os outros presets continuam na lista e valem quando
  escolhidos.
- **Aplicar RECOMENDADAS com ajustes de imagem sem custo:** nitidez do upscaler, iluminação global, sombras de luzes
  locais e espelhos entram na lista só quando o valor de agora está fora do ideal, cada um com Desfazer próprio.
- **Assistente do primeiro uso refeito:** telas Placa (console Series X ou Series S com selo do recomendado pela
  memória da placa), Tela (nome do monitor, resolução e Hz atuais, Saída, Taxa e Upscaler com explicação) e Jogo.
  Nada é regravado sem toque: uma resolução escolhida antes nas Opções continua como estava.
- **Pasta do jogo conferida a fundo** no assistente, no Sobre e no Jogar: caminho com colchetes, programa ausente,
  arquivo só na nuvem, pasta de pacote do sistema e arquivos faltando. O motivo aparece em linguagem de jogador, com o
  botão "Escolher a pasta do jogo" num aviso fixo do Início.
- **Cartão "O jogo fechou ao abrir":** quando o jogo fecha em segundos sem mostrar a janela, o Início diz o tempo e o
  motivo mais provável e oferece trocar a pasta quando a causa é ela.
- **Sobre com as duas pastas:** "Pasta do jogo" (a sua cópia do jogo) e "Pasta do ShieldSix", cada uma com caminho,
  estado, Abrir pasta e Trocar.
- **Relatórios ao time:** um crash é enviado sozinho, sem clique, com os dados da placa, do PC e o fim dos logs, tudo
  limpo de nome de usuário, nome do PC e pastas. Sem internet o relatório espera e vai no próximo início. Uma linha no
  assistente e no Sobre avisa, e um botão no Sobre desliga. O cartão de crash do Início mostra "Relatório enviado".
- **Botão de feedback no topo:** Bug, Sugestão ou Outro, com até 3 imagens (Anexar ou Ctrl+V), logs opcionais e
  contato opcional. Sem internet o texto fica guardado.
- **Limpar log:** botão vermelho na aba Log, com confirmação. Limpa só a tela; o log do jogo fica intacto.
- **Apoie o projeto:** caixa no Sobre e no Início, com botão que abre o link no navegador. No Início ela fecha no X
  até o launcher fechar.
- **Tempo jogado:** cada partida grava o tempo real de jogo, em destaque no topo do Desempenho, na lista de sessões,
  no Comparar e nos relatórios em PDF e Markdown.
- **Janela ao jogar:** com "Minimizar ao jogar" desligado o launcher não minimiza; fechar no X com o jogo aberto
  manda para a bandeja. Ao fechar o jogo o launcher volta na frente, sempre na aba Início.
- **Avisos do pré-voo dispensáveis:** cada aviso do Início tem "Entendi, não mostrar de novo" (volta se a placa
  mudar) e, quando dá, um botão que leva direto para a correção.
- **Aba Mods:** atalhos mostrados no tipo do controle ligado (com PlayStation, R1, Cruz, Quadrado e os demais);
  "Instalar o kit" direto pela aba; catálogo que já vem dentro do launcher e mensagens separadas para sem conexão,
  catálogo não encontrado e pausa do GitHub.
- **Lafy Music direto do repositório do autor:** a versão mais nova aparece no card, com instalação conferida por
  SHA-256 e os atalhos de teclado novos (T liga a rádio).
- **Opções novas da build** no catálogo, todas com texto de jogador em PT e EN: profundidade de campo, distorção de
  calor e bordas escuras (ligadas, como no jogo, e desligáveis) e várias correções e ajustes de desempenho opcionais,
  desligados por padrão, para você ligar e comparar.

### Corrigido

- **Ícones alinhados ao texto** em toda a interface, sem ficar 1 a 2 px altos.
- **Textos técnicos fora da tela:** a ajuda das Opções não mostra mais nomes de variável, de arquivo nem campos de
  bastidor; quase 100 textos reescritos para o jogador.
- **Kit:** a abertura não para quando a cópia do kit falha; se arquivos do kit sumirem, a tela avisa que um antivírus
  pode tê-los apagado e mostra como restaurar.
- **Aviso de duas placas:** aparece só para quem tem de fato duas placas em uso, por par de placas, e pode ser
  dispensado.

### Build do jogo

- **Shaders preparados de novo uma vez:** o cache de shaders mudou de versão. A primeira abertura depois de atualizar
  leva mais tempo enquanto prepara; depois volta ao normal.
- **Painel de FPS do F3 no visual do ShieldSix** e, como opção, uma tela de carregamento nova enquanto o jogo prepara
  os shaders antes da partida.
- **F10:** profundidade de campo, distorção de calor e bordas escuras desligáveis em Imagem; V-Sync ao vivo; tempo de
  jogo; Controles traduzidos nos 11 idiomas; teclas de pontuação como o seu teclado imprime; F10 mais rápido em 4K.
- **Correções de imagem:** reflexos, sombras de luzes locais, iluminação em blocos, cubos com gradiente e várias
  instruções de shader traduzidas com mais fidelidade.
- **Menos crashes:** montagem de pipeline que falhava agora vira um pipeline falho em vez de fechar o jogo; saves
  gravados em fila e drenados ao fechar; guardas novas em geração de quadros e em leituras do disco.
- **Controles, como opções para ligar:** rótulos Nintendo, entrada PlayStation nativa, vibração desligável, roda
  radial com mouse, direção progressiva no teclado e gatilho parcial no teclado e mouse.
- **Placas AMD e Intel Arc:** a build usa ajustes próprios de runtime quando detecta essas placas.
- **Ajustes de desempenho e de travadas opcionais, todos desligados por padrão:** computação assíncrona, prioridade
  das threads, AMD Anti-Lag 2, escolha do monitor, reaproveitamento de memória da placa e dezenas de outros. Sem ligar nenhum, o jogo roda como antes.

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
