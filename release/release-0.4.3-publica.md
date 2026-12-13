# ShieldSix 0.4.3

Atualização rápida sobre a 0.4.2. Quem já tem a 0.4.2 recebe pelo próprio launcher. Saves, cache, logs e ajustes
ficam como estão. Os shaders já preparados na 0.4.2 continuam valendo.

## Novidades da 0.4.3

- **Tela de carregamento nova ligada por padrão:** enquanto o jogo prepara os shaders no início, aparece uma tela
  escura com um círculo girando, a porcentagem e quantos já foram carregados. Dá para voltar à barra fina do topo em
  Opções do jogo.
- **Computação assíncrona ligada por padrão:** o trabalho de compute do jogo roda numa fila própria da placa, ao lado
  do gráfico, para melhorar as quedas de quadro. Em placas Radeon RX 6000 ela continua desligada sozinha. Se aparecer
  sombra escura ou imagem estranha, desligue em Opções do jogo.
