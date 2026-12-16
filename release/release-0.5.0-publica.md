# ShieldSix 0.5.0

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
