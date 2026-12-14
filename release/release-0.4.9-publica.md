# ShieldSix 0.4.9

Mais estabilidade, correções de imagem para placas AMD e NVIDIA, e um launcher que diz em palavras simples por que o
jogo fechou. Quem já tem o ShieldSix recebe pelo próprio launcher. Saves, logs e ajustes ficam como estão.

**Importante:** a primeira abertura depois de atualizar demora mais na tela de carregamento, porque os gráficos são
preparados de novo uma vez. O card **Preparar shaders** do Início aparece de novo e faz isso sozinho: a janela do jogo
abre por alguns minutos e fecha sozinha. Em placas AMD esse preparo leva mais tempo que o normal.

## Quando o jogo fecha sozinho

- **O launcher diz qual programa de fora estava dentro do jogo** na hora do fechamento: OBS, RivaTuner, TikTok LIVE
  Studio, sobreposições como as do Discord, da Steam, da NVIDIA e da AMD, ReShade e mods. A explicação vem em texto
  simples, com o que fazer.
- **O jogo anota os programas de fora que entram nele** enquanto roda, e essa lista vai junto no relatório de
  fechamento.
- **Botão "Abrir uma vez sem mods"**: quando um mod aparece como suspeito, dá para abrir o jogo uma vez sem nenhum mod
  e ver se o problema some.
- **Aviso de pouca memória do Windows**: se o fechamento aconteceu com a memória do sistema quase cheia, o launcher
  avisa e explica como resolver.
- **Aviso antes de jogar** quando o OBS, o RivaTuner ou o TikTok LIVE Studio estão abertos. Se você grava ou transmite,
  use **Captura de janela** em vez de captura de jogo.

## Placas AMD

- **Menos fechamentos ao entrar no mundo** e ao preparar os gráficos.
- **Fim de falhas de imagem** em decalques, sombras e rostos de pessoas.
- **Ray tracing mais estável** nos primeiros segundos de jogo e depois das telas de carregamento.
- **Fim dos quadrados pretos** que apareciam em alguns efeitos.
- Na tela de Opções, o que é só de NVIDIA fica indicado e o que é só de AMD ganha selo próprio.

## Placas NVIDIA

- **Fim das sombras em blocos** em algumas placas, como a RTX 5060.
- **Correções de imagem** em sombras e transparências.
- **Geração de quadros mais estável**: o jogo não fecha mais por causa dela quando a placa de vídeo já tinha parado de
  responder, e o envio de quadros não briga mais com o desenho da cena.

## Jogo mais liso

- **Melhor uso do processador**: o trabalho de cada quadro é dividido de acordo com quantos núcleos o seu PC tem.
- **Carregamento do mundo mais leve** em processadores com menos núcleos e menos engasgo ao andar rápido pela cidade.
- **Memória de vídeo e do sistema liberadas mais cedo** quando o jogo não precisa mais delas.

## Estabilidade

- **Som sem falhas** em processadores com muitos núcleos.
- **Menos fechamentos** ao minimizar e voltar ao jogo, e com a escala de imagem em 100%.
- Várias **correções de travamento e de fechamento** inesperado.
