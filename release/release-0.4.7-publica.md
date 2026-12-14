# ShieldSix 0.4.7

Um launcher que aprende com o seu PC: ele lê o registro de cada partida e se ajusta sozinho. Além disso, mais FPS,
menos engasgos e um contador de FPS novo. Quem já tem o ShieldSix recebe pelo próprio launcher. Saves, logs e
ajustes ficam como estão.

**Importante:** a primeira abertura depois de atualizar demora bem mais na tela de carregamento (pode passar de 15
minutos, com o processador em 100%). O jogo e o driver da placa preparam todos os gráficos de novo. Acontece uma vez
só; nas aberturas seguintes carrega em segundos. A novidade: o card **Preparar shaders** no Início faz isso sozinho,
em segundo plano, logo depois de atualizar. A janela do jogo abre por alguns minutos e fecha sozinha. Se preferir,
clique em "Agora não" e prepare depois.

## Launcher que se molda ao seu PC

- **Ajuste automático:** depois de cada partida, o launcher lê o registro do jogo e ajusta a memória de vídeo e o
  carregamento para a sua placa. Ele mostra o que mudou, conta as partidas e tem o botão **Desfazer**. Dá para
  desligar em Opções.
- **Preparar shaders sozinho:** depois de atualizar, os gráficos são preparados em segundo plano, sem você precisar
  esperar na tela de carregamento.
- **Comparar A/B:** escolha duas partidas e veja qual rodou melhor (FPS, travadas e quadros mais lentos). Também dá
  para testar um ajuste e comparar.

## Jogo mais liso

- **Mais FPS e menos engasgos**, principalmente em placas de até 12 GB.
- **Menos uso de processador** por quadro.
- **Ritmo de quadros mais uniforme** com geração de quadros.
- **Menos pausas na placa de vídeo:** sincronizações seguidas são unidas e cópias repetidas da profundidade da cena
  são puladas.

## Contador de FPS novo

- Visual novo para o contador **simples** e o **completo**, com o escudo do ShieldSix.
- FPS grande e colorido (verde, amarelo ou vermelho), números alinhados e gráfico mais limpo.
- A tecla F9 continua alternando entre simples, completo e desligado.

## Imagem

- **Fim da mancha preta piscando na fumaça.**
- **Sem partículas piscando** e **sol sem quadradinhos piscando**.
- **Árvores e objetos sem tremer.**
- **Correções de ray tracing** (reflexos e iluminação).
- **Cópias de profundidade** que ficavam faltando em alguns efeitos agora são feitas.

## Placas de 8 GB

- **Fim da tela escura com som** ao salvar pelo menu ou abrir o mapa e o celular em placas de 6 e 8 GB.

## Controle e teclado

- **Fim do botão fantasma:** um botão do controle lido como preso não vira mais uma tecla do teclado que nunca solta,
  nem prende o menu.
- Com a **roda de armas** aberta, as teclas fazem o que a tela mostra.

## Estabilidade

- O **verificador de shaders** libera a memória direito ao terminar.
- A **limpeza do cache de shaders da placa NVIDIA** (opção experimental) também age logo depois de uma leva de
  gráficos novos durante o jogo.
- Várias **correções de travamento e de fechamento** inesperado.

## Melhorias da 0.4.7

- Nova seção em **Opções > Melhorias da 0.4.7**: cada novidade do jogo vem ligada e tem a sua própria chave para
  desligar, separadas em Memória, Processador e placa de vídeo, e Shaders e imagem. Se algo ficar estranho no seu
  PC, desligue só aquela.

## Mais no launcher

- **Meus wallpapers:** use as suas próprias imagens de fundo, em Sobre.
- **Botão Apoiar** em destaque no canto superior esquerdo.
- Busca de atualização mais confiável em alguns Windows.
