# ShieldSix 0.6.0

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
