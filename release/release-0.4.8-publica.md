# ShieldSix 0.4.8

Uma correção rápida em cima da 0.4.7. Quem já tem o ShieldSix recebe pelo próprio launcher. Saves, logs e ajustes
ficam como estão.

Depois de atualizar, o card **Preparar shaders** do Início aparece de novo uma vez para a versão nova. Deixe ele
terminar: a janela do jogo abre por alguns minutos e fecha sozinha.

## Correções

- **Fim do aviso "a preparação dos shaders não terminou"**, que aparecia mesmo com os shaders prontos. O preparo de
  shaders agora fecha o jogo do jeito seguro.
- **O launcher mostra o motivo quando o jogo fecha com erro** durante o preparo (o código do erro). Se os shaders já
  ficaram prontos, ele avisa e não pede para preparar de novo.

## Novo

- **Dividir o trabalho de desenho entre os núcleos**, em Opções > Desempenho e memória (desligada por padrão). Ajuda
  quando o processador é o limite, como na cidade cheia ou com carro rápido. Se algo piscar ou travar, desligue.
