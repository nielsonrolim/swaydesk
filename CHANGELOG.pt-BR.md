# Novidades

O que muda em cada versão do Swaydesk, em português a partir da 0.1.4. As versões anteriores estão no [CHANGELOG.md](CHANGELOG.md), em inglês. Cada versão sai primeiro em pacotes e, logo depois, em imagens de instalação. As atualizações chegam pelo `apt upgrade` ou pelo `pacman -Syu`.

## 0.2.6 — 2027-01-02

Mais opções de janelas nas Configurações, e um app Tema que não muda nada até você apertar Aplicar.

### Ao atualizar

- **De qualquer versão 0.2:** `sudo apt upgrade` ou `pacman -Syu`. Da 0.2.4 ou anterior, leia também as notas das versões no meio.
- **Saia da sessão e entre de novo depois de atualizar.** Várias das mudanças abaixo começam nesse login.
- **Na tela de login, a sessão agora se chama "Swaydesk"**, em vez de "Sway Desktop". A sessão que você tinha escolhido continua escolhida.

### Novidades

- **Um painel Janelas nas Configurações:** organização automática, bordas, espaçamentos, opacidade das janelas dos apps, foco que segue o mouse e a tecla que move as janelas com o mouse. Ele substitui a entrada Sway, compartilha os valores com o Sway Tweaks e tem um botão que abre o Sway Tweaks quando ele está instalado.
- **Caps Lock e Compose nas Configurações.** O painel Teclado escolhe o que o Caps Lock faz e qual tecla é a Compose.
- **O layout das janelas aparece na tela quando um atalho o muda**, com um desenho pequeno e o nome, no lugar em que aparece o volume.
- **Com o WezTerm ligado no app Tema, as abas dele também seguem o tema.** A barra de abas padrão do WezTerm precisa de mais uma linha no seu `wezterm.lua`, que o app Tema mostra.

### Mudanças

- **Tudo no app Tema espera o Aplicar**, também o tamanho do cursor, os componentes, os apps externos e os efeitos do SwayFX. O painel Aparência das Configurações funciona do mesmo jeito.
- **As Configurações e o app Tema abrem na hora.** Com muitos temas instalados, levavam até 2 segundos. As Configurações agora abrem no painel Desktop.
- **O lançador segue a opacidade que você escolhe para os componentes**, e a tela atrás dele escurece antes de ele aparecer, não depois.

### Correções

- **No Misto, textos e ícones não ficam mais escuros sobre um fundo escuro.** Acontecia com alguns temas GTK claros, como o Mint-Y. A tela de login tem a mesma correção, e a tela de bloqueio também, menos no Debian 13; as duas em todos os modos.
- **A grade de apps não abre mais depois que você usa o mouse com o Super** numa janela ou na área de trabalho.
- **No Debian 13, uma notificação volta depois que todos os monitores desligam ao mesmo tempo.** Na primeira vez depois do login, ela só continuava na central de notificações.
- **Uma gravação interrompida não muda mais os seus ajustes no próximo login.** Se as Configurações, o app Telas ou o app Tema paravam no meio de uma gravação, sobrava um arquivo que o Sway carregava por cima do certo. Os arquivos deixados por versões anteriores somem no próximo login.

### Limitações conhecidas

- **Com uma notificação já na tela, o primeiro clique em outra que chega debaixo do ponteiro parado ainda pode ir para a janela de baixo.** Mexer um pouco o ponteiro antes evita.
- **Depois que um monitor desliga e liga com um menu, um popup ou a troca de janelas aberta, às vezes nenhuma janela fica com o teclado.** Clique numa janela; se não bastar, vá para outra área de trabalho e volte. Não é novo.
- **Com o método de entrada fcitx5 rodando, segurar o Alt+Tab não mostra o cartão das janelas, e apertar Tab de novo não chega a uma terceira janela.** Um Alt+Tab só ainda vai para a janela anterior. As nossas ISOs do Debian 13 e do Arch ligam o fcitx5. Com os pacotes, ele só roda se você o configurou ou, no Arch, se o pacote `fcitx5` está instalado. Não é novo. Para evitar, desligue o fcitx5: em `[enabled]`, no `~/.config/swaydesk/config.toml`, ponha `input_method = false`. No Arch, rode também o comando abaixo, que desliga o fcitx5 só no Swaydesk: os outros desktops ficam como estão. Depois, saia da sessão e entre de novo. Sem o fcitx5, `'` e depois `c` pode dar `ć` em vez de `ç` no Chromium e nos apps Electron.

  ```bash
  sh -c 'f=~/.config/autostart/org.fcitx.Fcitx5.desktop; src=/etc/xdg/autostart/org.fcitx.Fcitx5.desktop
  [ ! -e "$src" ] || [ -e "$f" ] || { mkdir -p ~/.config/autostart && sed "/^\[Desktop Entry\]\$/a NotShowIn=sway;" "$src" > "$f"; }'
  ```

  Se esse arquivo já existe, o comando não mexe nele: acrescente a linha `NotShowIn=sway;`, embaixo de `[Desktop Entry]`. Se você rodou o comando que estas notas davam antes, que desligava o fcitx5 em todos os desktops, apague o arquivo que ele criou, `~/.config/autostart/org.fcitx.Fcitx5.desktop`, e rode este.

- **No Debian 13 sem o fcitx5 rodando, depois que um monitor desliga e liga com o seletor de janelas aberto, às vezes o Alt+Tab seguinte só mostra o cartão por cerca de um segundo e não troca de janela**, mesmo com o Alt ainda pressionado. Acontece quando nenhuma janela está com o teclado. O teclado volta para a janela que você estava usando, e o Alt+Tab depois desse funciona normalmente. Não é novo.
- **Nas Configurações, uma mudança no painel Teclado pode não valer na hora, embora o painel diga que sim.** Acontece quando a sua configuração do Sway tem um bloco só para aquele teclado (`input "…"`) e nenhum `input type:keyboard`. A escolha fica salva: rode `swaymsg reload` num terminal, ou saia e entre de novo. Não é novo, mas também afeta as novas opções de Caps Lock e Compose.
- **O próprio Sway pode cair quando um monitor é ligado de novo, e isso encerra a sessão.** Um caso conhecido: o monitor que você está usando sai quando só mostra uma janela flutuante fixa (como um vídeo em miniatura), e o outro tem uma janela em tela cheia. É um defeito do Sway (1.10.1, 1.11 e 1.12), também sem o Swaydesk. Nesse caso, clique na janela em tela cheia antes de desligar o monitor.
- **No Debian 13 com o KDE também instalado, a sessão Swaydesk abre com uma janela branca cobrindo a área de trabalho.** Ela é do `xwaylandvideobridge`, do KDE, que inicia sozinho no login. Fechar a janela resolve até o próximo login. Para ele não abrir no Swaydesk e continuar no KDE, rode o comando abaixo, saia e entre de novo. Não é novo.

  ```bash
  mkdir -p ~/.config/autostart && sed '/^\[Desktop Entry\]/a OnlyShowIn=KDE;' /etc/xdg/autostart/org.kde.xwaylandvideobridge.desktop > ~/.config/autostart/org.kde.xwaylandvideobridge.desktop
  ```

- **Principal e pilha: se uma janela fecha com a tela bloqueada, logo depois de o monitor em uso desligar, o teclado pode estar no outro monitor quando você volta.** Clique na janela que estava usando. Não é novo.
- **Principal e pilha: numa área de trabalho que o Sway mantém em linhas, fechar a janela em uso pode passar o teclado para uma janela lado a lado, e não para a flutuante que você usava antes.** Clique na flutuante. Não é novo.
- **A grade de apps ainda pode abrir quando você solta o Super** depois de um Super+clique na barra, na dock ou num menu, ou de um atalho seu com o Super e um botão do mouse, se nada mudou na tela.
- **Um WezTerm que já está aberto só mostra as cores novas depois de Ctrl+Shift+R.**
- **Só as janelas do Swaydesk, o lançador dele e a seleção de região se fecham quando a tela bloqueia.** Menus de outros programas, outros lançadores e um comando de bloqueio seu não estão cobertos.
- **A bandeja não desenha ícones XPM, TIFF, TGA nem PNM.**
- **No Claro, um ícone quase branco de um tema que não é o Papirus, ou enviado como arquivo de imagem, pode ficar difícil de ver na barra ou numa notificação.**
- **Com um tema GTK claro cujo fundo não dá para ler dos arquivos, os componentes continuam escuros no Claro.**
- **No Ubuntu 26.04 e no Debian 13, uma atualização do pacote `gdm3` pode trazer o GDM de volta como tela de login.** Ainda dá para entrar: escolha "Swaydesk" na lista de sessões do GDM. O README, em "A tela de login do Swaydesk", tem os comandos para ter a nossa de volta ou ficar com o GDM.

## 0.2.5 — 2026-12-28

Componentes claros para um tema claro, e um arranjo principal e pilha que acompanha você.

### Ao atualizar

- **De qualquer versão 0.2:** `sudo apt upgrade` ou `pacman -Syu`. Da 0.2.3 ou anterior, leia também as notas das versões no meio.
- **Saia da sessão e entre de novo depois de atualizar.** O Claro e as mudanças nas notificações e no arranjo principal e pilha começam nesse login.
- **Se você já usa um tema claro, nada muda sozinho.** Você começa no Misto, com a aparência de antes.

### Novidades

- **Claro, Misto e Escuro no app Tema.** No Claro, a barra, a bandeja, os popups, os menus, a dock e a grade de apps também ficam claros. Depois desse primeiro login, a troca não reinicia a sessão. O Misto os mantém escuros com janelas claras, como os temas claros eram até agora. O bloqueio e a tela de login continuam escuros nos três.
- **O app Tema está de cara nova.** Um desenho da área de trabalho mostra o tema, o estilo e a cor antes de aplicar, com cartões para Claro, Misto e Escuro e uma miniatura de cada tema. As principais cores de destaque ficam numa linha só; "Mais cores" tem as outras e um campo para digitar a sua. O tamanho do cursor, os interruptores dos componentes, os apps externos e os efeitos do SwayFX continuam valendo na hora. O app também cabe numa janela estreita.
- **Uma nova cor das pastas chega à dock e aos apps abertos sem um novo login.** No Debian 13, uma janela do Arquivos que já está aberta pode ficar com a cor antiga até você abrir outra ou trocar de área de trabalho.

### Correções

- **Um clique fecha a notificação que aparece debaixo do ponteiro parado.** Até agora o primeiro clique ia para a janela de baixo.
- **Uma notificação na tela volta quando um monitor desliga e liga.** Falta um caso, nas limitações abaixo.
- **Principal e pilha: uma janela que você manda embora logo depois de abrir fica onde você a pôs.** Enviada a outro monitor ou a outra área, guardada no scratchpad ou posta a flutuar bem na hora em que as janelas se rearrumavam, ela podia voltar. As outras continuam arrumadas, uma pilha em abas continua em abas, e vale também com ícones e sinais no nome da área.
- **Principal e pilha: uma tecla apertada enquanto as janelas se rearrumam não para mais a arrumação.**
- **Principal e pilha: o foco e o ponteiro ficam onde devem.** Se a janela em uso sai ou fecha durante a arrumação, o foco vai para a usada antes dela, mesmo com uma flutuante por perto. O ponteiro não se mexe, mesmo com `mouse_warping container`.
- **Principal e pilha: um app que entra em tela cheia bem na hora em que as janelas se rearrumam continua em tela cheia**, e as outras mantêm a largura. Uma divisão na área principal também continua quando uma aba sai da pilha.

### Limitações conhecidas

- **No Debian 13, se todos os monitores forem desligados ou desconectados ao mesmo tempo com uma notificação na tela, na primeira vez depois do login ela não volta para a tela.** Ela continua na central de notificações. A tela que só apaga por inatividade não é afetada.
- **Com uma notificação já na tela, o primeiro clique em outra que chega debaixo do ponteiro parado ainda pode ir para a janela de baixo.** Mexer um pouco o ponteiro antes evita.
- **Depois que um monitor desliga e liga com um menu, um popup ou a troca de janelas aberta, às vezes nenhuma janela fica com o teclado.** Clique numa janela para continuar digitando; se não bastar, vá para outra área de trabalho e volte. Não é novo.
- **Se uma janela fecha sozinha com a tela bloqueada, logo depois de o monitor em uso desligar, o teclado pode estar no outro monitor quando você volta.** Só com o arranjo principal e pilha. Clique na janela que estava usando. Não é novo.
- **Principal e pilha: numa área de trabalho que o Sway mantém em linhas, fechar a janela em uso pode passar o teclado para uma janela lado a lado, mesmo que antes você estivesse numa flutuante.** Clique na flutuante para voltar a ela. Não é novo.
- **Só as janelas do Swaydesk, o lançador dele e a seleção de região se fecham quando a tela bloqueia.** Menus de outros programas, outros lançadores e um comando de bloqueio seu não estão cobertos.
- **A bandeja não desenha ícones XPM, TIFF, TGA nem PNM.**
- **No Claro, um ícone quase branco de um tema que não é o Papirus, ou enviado como arquivo de imagem, pode ficar difícil de ver na barra ou numa notificação.**
- **Com um tema GTK claro cujo fundo não dá para ler dos arquivos, os componentes continuam escuros no Claro.**
- **No Ubuntu 26.04 e no Debian 13, o GDM pode voltar a ser a tela de login.** Se você trocou o GDM pela tela de login do Swaydesk, uma atualização do pacote `gdm3` pode trazer o GDM de volta na próxima reinicialização. Ainda dá para entrar: escolha "Sway Desktop" na lista de sessões do GDM. Os comandos para ter de volta a tela de login do Swaydesk, ou para voltar de vez ao GDM, estão no README, em "A tela de login do Swaydesk".

## 0.2.4 — 2026-12-26

Uma barra própria no topo da tela, no lugar da Waybar.

### Como atualizar

- **De qualquer versão 0.2:** `sudo apt upgrade` ou `pacman -Syu`. Da 0.2.2 ou de uma mais antiga, leia também as notas das versões do meio.
- **Saia da sessão e entre de novo depois de atualizar.** A barra nova começa nesse login; até lá, fica a antiga.
- **Se você personalizou a Waybar, essas mudanças se perdem na sessão do Swaydesk.** A barra nova não lê o `config.jsonc` nem o `style.css` da Waybar, e não há opção para voltar a ela. Os itens desligados nas Configurações, em Desktop, ou na tabela `[enabled.bar]` do `config.toml` continuam desligados.
- **A Waybar continua instalada, mas sem uso.** O Swaydesk não precisa mais dela, e ela não abre como uma segunda barra. Se você a usa em outro lugar, no Debian ou no Ubuntu, rode `sudo apt-mark manual waybar`: sem isso, o `apt autoremove` pode removê-la, já que nada do Swaydesk a pede mais. Se não usa, pode removê-la você mesmo: `sudo apt remove waybar` ou `sudo pacman -Rs waybar`.

### Mudou

- **A barra agora faz parte do Swaydesk.** Ela tem o mesmo visual, os mesmos itens e os mesmos popups de antes, e vem no pacote novo `swaydesk-topbar`, instalado com o `swaydesk-desktop`. Ligar ou desligar um item e trocar a cor de destaque ou o tema não a reiniciam mais. Se ela cair, abre de novo sozinha, e uma notificação avisa se isso continuar acontecendo.
- **Ícones nos menus da bandeja.** As linhas do menu de um app na bandeja mostram os ícones que o app define.
- **Botões de fechar, fixar e apagar maiores.** O botão de fechar de uma notificação e os de fixar e apagar da lista da área de transferência ficaram mais fáceis de acertar.
- **As imagens de instalação não trazem mais a Waybar.**

### Corrigido

- **Os menus e popups do Swaydesk não recebem mais o que você digita na tela de bloqueio.** Se o menu da sessão, a grade de apps, o menu da dock, a lista da área de transferência, o painel de captura, a troca de janelas ou um popup da barra estivesse aberto quando a tela bloqueava, ele podia receber o que era digitado ali, inclusive a sua senha, e agir. Agora eles se fecham quando a tela bloqueia e não abrem enquanto ela está bloqueada. O lançador e uma seleção de região aberta, de captura ou gravação, também se fecham. Uma confirmação de reiniciar ou desligar volta depois do desbloqueio e conta de novo desde o início.
- **Uma confirmação de reiniciar ou desligar deixada contando não age mais logo depois de acordar.** Podia acontecer em computadores que dormem em "suspend to idle". A contagem recomeça quando a tela está acesa.
- **O lançador funciona sobre o menu da dock.** Agora ele recebe o teclado, e o Esc o fecha. No Debian 13, o mesmo vale para um popup da barra, um menu da bandeja e a grade de apps.
- **A barra volta depois que um monitor desliga e liga.** Com a Waybar, às vezes ela só voltava no login seguinte.
- **Um toque rápido no Super abre a grade de apps também depois de um atalho.** Logo depois de um atalho como Super+2, o primeiro toque rápido no Super muitas vezes não fazia nada.

### Limitações conhecidas

- **Depois que um monitor desliga e liga com um menu, um popup ou a troca de janelas aberta, às vezes nenhuma janela fica com o teclado.** Clique numa janela para continuar digitando; se não bastar, vá para outra área de trabalho e volte. Não é novo: a 0.2.3 também faz isso.
- **A correção da tela de bloqueio vale para as janelas do Swaydesk, o lançador dele e a seleção de região.** Menus de outros programas, outros lançadores e um comando de bloqueio seu não estão cobertos.
- **A bandeja não desenha ícones XPM, TIFF, TGA ou PNM.**
- **Com o arranjo principal e pilha, uma janela enviada a outro monitor logo depois de abrir pode voltar ao monitor de onde saiu.** É raro, nenhuma janela se fecha, e enviá-la de novo funciona. Não é novo: a 0.2.3 também faz isso.
- **Se uma notificação aparece com o ponteiro já parado onde fica o botão de fechar, o primeiro clique não a fecha e vai para a janela que está embaixo.** Mexer um pouco o ponteiro antes de clicar evita isso. Não é novo: a 0.2.3 também faz isso.
- **No Ubuntu 26.04 e no Debian 13, o GDM pode voltar a ser a tela de login.** Se você trocou o GDM pela tela de login do Swaydesk, uma atualização do pacote `gdm3`, como a que o Ubuntu está oferecendo agora, traz o GDM de volta na próxima reinicialização. Ainda dá para entrar: escolha "Sway Desktop" na lista de sessões do GDM. Não é novidade da 0.2.4: a 0.2.3 também é afetada. Para ter de volta a tela de login do Swaydesk, rode estes três comandos e reinicie; o último a mantém quando o `gdm3` é reinstalado ou reconfigurado:

  ```
  sudo systemctl disable gdm3
  sudo systemctl enable greetd
  echo /usr/sbin/greetd | sudo tee /etc/X11/default-display-manager
  ```

  Para voltar ao GDM depois no Ubuntu (não no Debian 13, veja abaixo), rode estes e reinicie:

  ```
  sudo systemctl disable greetd
  echo /usr/sbin/gdm3 | sudo tee /etc/X11/default-display-manager
  sudo systemctl enable gdm3
  ```

  No Debian 13 estes comandos não funcionam, porque ali o `systemctl enable gdm3` não faz nada: use os comandos do Debian que estão no README, em "A tela de login do Swaydesk".

## 0.2.3 — 2026-12-25

Áreas de trabalho próprias em cada monitor, monitores numa segunda placa de vídeo, uma janela principal com uma pilha ao lado, e componentes com o fundo do seu tema escuro.

### Como atualizar

- **De qualquer versão 0.2:** `sudo apt upgrade` ou `pacman -Syu`. Da 0.2.1 ou de uma anterior, leia também as notas das versões do meio.
- **Saia da sessão e entre de novo depois de atualizar.** Com dois monitores ou mais, é nesse login que cada um ganha as suas áreas de trabalho.

### Novo

- **Cada monitor tem as suas áreas de trabalho.** Com dois monitores ou mais, Super+1 a Super+9 e a barra ficam no monitor em uso. Quando um é desconectado, as janelas dele vão para as áreas de trabalho do que ficou, e voltam quando ele volta. Se o teclado estava nele, volta também, a não ser que você tenha mudado de janela ou de área de trabalho nesse meio-tempo, ou esteja usando o outro monitor na hora (no Debian 13, ele também pode voltar enquanto você digita lá sem parar). Vale a partir do próximo login; com um monitor só, nada muda. Desligue em "Workspaces separados em cada monitor", nas Configurações, na página Desktop, ou com `workspaces_per_monitor = false` na tabela `[enabled]` do `config.toml` e `swaymsg reload`. "Monitor principal", em Telas, ou `primary_monitor`, escolhe o primeiro monitor: é gravado ao clicar em Aplicar (ou em Manter, se o layout também mudou) e também vale a partir do próximo login. Um monitor principal que acende depois de a sessão começar só vale a partir do login seguinte. Se você tem um atalho ou script seu com `workspace number 3`, ele vai para o primeiro monitor: use `swaydesk-workspaces go 3` para o monitor em uso. O recurso todo fica desligado se o seu config do Sway já fixa áreas de trabalho em saídas. Vem no pacote novo `swaydesk-workspaces`, instalado com o `swaydesk-desktop`.
- **Monitor na segunda placa de vídeo.** Num computador com duas placas de vídeo, como um notebook com Intel e NVIDIA, a sessão agora pode abrir também a outra placa quando ela tem uma saída externa, para o monitor ligado a essa porta poder aparecer. Vem desligado: ponha `external_gpu = true` no `[enabled]` do `~/.config/swaydesk/config.toml` e entre de novo. A placa da tela interna continua a desenhar o desktop. A outra pode ficar acordada e gastar mais bateria, mesmo sem monitor. Se a outra placa não conseguir mostrar o desktop, por exemplo com o driver quebrado, o monitor dela fica desligado, a tela principal continua funcionando e um aviso explica.
- **Principal e pilha.** Com `auto_tiling = "main-stack"` (`swaydesk-desktop-config set auto_tiling main-stack` e depois `swaymsg reload`), a janela mais nova fica numa área principal à esquerda e as outras empilhadas à direita; as teclas de mover e o arrasto com o mouse mudam a ordem. Respeita o `auto_tiling_workspaces`. Vem no pacote novo `swaydesk-main-stack`, instalado com o `swaydesk-desktop`.
- **Organização automática só onde você quiser.** A chave nova `auto_tiling_workspaces` lista as áreas de trabalho em que a organização automática vale (`swaydesk-desktop-config set auto_tiling_workspaces 1,3` e depois `swaymsg reload`; `all` volta a todas).

### Mudou

- **Os componentes usam o fundo do tema GTK.** Com um tema escuro, a barra, a dock, a grade de apps, os popups, as notificações e a tela de bloqueio usam a cor de janela do tema no lugar de um cinza fixo; aplicar outro tema no Swaydesk muda esses componentes sem sair da sessão. Continuam cinza com um tema claro, com um cujo fundo é claro demais para texto branco, ou quando a cor do tema não se lê nos arquivos dele (o Adwaita-dark, por exemplo). A tela de login não muda. Se você mudou o fundo da barra no style.css da Waybar, ponha "name": "no-opacity" na barra, no config da Waybar, para ficar com o seu.
- **As gravações de tela têm 30 quadros por segundo constantes.** Antes, só entrava um quadro quando a tela mudava, e alguns players e editores lidam mal com um arquivo assim.

### Corrigido

- **Uma confirmação de reiniciar ou desligar não age mais depois de substituída.** Às vezes, quando o menu de sessão, uma confirmação ou o painel de captura e gravação abria sobre outro, o novo ficava sem como ser fechado ao abrir de novo, e uma confirmação deixada assim ainda agia ao fim da contagem. Agora ele fecha direito, a confirmação só age enquanto é a atual, e uma notificação avisa quando uma ação não foi feita.
- **Menus e confirmações não agem mais sem serem vistos.** No Sway 1.10 (Debian 13), o menu da sessão, um popup da barra, o painel de captura ou a grade de apps podiam ficar invisíveis, segurando o teclado, depois de o monitor deles ser desligado e ligado; agora fecham. A confirmação de reiniciar ou desligar só faz a contagem com a tela acesa e desbloqueada, e uma tecla apertada para acordar a tela não sai da sessão, suspende, reinicia nem desliga. Se o monitor da confirmação sai, ela pode ser cancelada; peça de novo. A grade de apps recebe a correção no próximo login.
- **Sair da sessão não avisa mais que falhou.** O Sway fechava antes de responder ao pedido, então uma saída que funcionou deixava o aviso "Falha ao executar: Sair" para a sessão seguinte. Agora esse erro não é avisado quando o Sway fecha em até 10 segundos.
- **A tela de login usa só a placa de vídeo principal.** Com duas placas, uma delas sem 3D, ela podia ficar preta. Um monitor ligado só à segunda placa não mostra a tela de login.
- **Instalação no Linux Mint 27.** Instalar o `swaydesk-desktop` não para mais num conflito de arquivos entre o `bibata-cursor-theme` e o `mint-cursor-themes` do Mint: são usados os cursores que o Mint já tem.
- **A janela "está compartilhando sua tela" do navegador volta a ser escondida.** Com o Chromium 156 ela ficava na tela; agora vai para o scratchpad como antes, inclusive com áudio compartilhado ou com o navegador em espanhol. Vale depois de sair da sessão e entrar de novo.
- **A gravação de tela usa a placa de vídeo.** Ela era codificada pelo processador mesmo onde a placa consegue codificar H.264. Se o codificador da placa falhar ao iniciar, a gravação segue pelo processador.
- **Parar uma gravação logo no começo não diz mais que ela foi salva.** Ficava um vídeo sem nada; agora o arquivo é apagado e o aviso diz que a gravação foi curta demais.
- **`Include` e `Set` com maiúscula nos seus arquivos do Sway também são lidos.** Os atalhos desses arquivos faltavam na janela de atalhos, e uma cor de destaque nova cobria as cores de borda deles até o próximo reload.

### Limitações conhecidas

- **A barra pode não voltar depois que um monitor é desligado e ligado.** Sair da sessão e entrar de novo a traz de volta, e reiniciar só a barra, num terminal, também: `/usr/libexec/swaydesk/sway-waybar restart` (no Arch, `/usr/lib/swaydesk/sway-waybar restart`). No Debian 13, ela muitas vezes volta sozinha depois de cerca de um minuto. Não é novidade desta versão: a 0.2.2 também faz isso.
- **Depois que um monitor é desligado e ligado com um menu, um popup ou o alternador de janelas aberto, às vezes nenhuma janela fica com o teclado.** Clique numa janela para continuar digitando; se não bastar, vá para outra área de trabalho e volte. Não é novidade desta versão: a 0.2.2 também faz isso.

## 0.2.2 — 2026-12-23

Janelas que se organizam sozinhas em espiral, um app novo para os ajustes do próprio Sway, a troca da cor de destaque sem a tela piscar, e uma central de notificações que continua rápida com um histórico longo.

### Como atualizar

- **De qualquer versão 0.2:** `sudo apt upgrade` ou `pacman -Syu`. Da 0.2.0.2 ou de uma anterior, leia também as notas da 0.2.1 abaixo.
- **Saia da sessão e entre de novo depois de atualizar.** O dock, a grade de apps, o indicador de volume e o alternador de janelas que já estão rodando ainda são os antigos, e só seguem um destaque novo depois desse login.

### Novo

- **Organização automática das janelas: a espiral.** Com `auto_tiling = "spiral"` no `~/.config/swaydesk/config.toml`, cada janela nova divide a que está em foco pelo lado mais comprido. Vem desligada; o `swaymsg reload` aplica a mudança. Ela usa o pacote `autotiling` da sua distribuição: recomendado no Debian e no Ubuntu, opcional no Arch (`sudo pacman -S autotiling`) e já instalado nas ISOs. Uma divisão escolhida à mão pode ser desfeita quando a próxima janela abrir.
- **Sway Tweaks, um app novo para os ajustes do próprio Sway:** bordas, espaçamentos, foco e mouse, áreas de trabalho e layout. É um pacote separado, o `sway-tweaks`, que funciona em qualquer desktop com Sway; as ISOs novas o trazem, e nos outros casos você o instala do mesmo repositório. Com ele instalado, as Configurações ganham uma entrada "Sway" que o abre.
- **Miniaturas de imagens e vídeos no Thunar.** No Debian e no Ubuntu, o `swaydesk-desktop` agora recomenda o `tumbler` e o `tumbler-plugins-extra`. No Arch eles são opcionais: `sudo pacman -S tumbler ffmpegthumbnailer`. As ISOs novas os trazem.

### Mudou

- **A central de notificações mostra as 5 mais recentes de cada app,** com um link "Mostrar mais N" para o resto. O histórico continua guardando até 200.

### Corrigido

- **A tela não pisca mais quando a cor de destaque muda,** no app Tema ou no primeiro login do dia, quando o destaque acompanha o papel de parede novo do Bing. O Sway, a barra, o dock, a grade de apps, o indicador de volume e o alternador de janelas agora trocam de cor no lugar, sem reiniciar. As cores de borda que você mesmo definiu (linhas `client.*` no `99-local.conf` ou no Sway Tweaks) continuam valendo. O Sway só recarrega quando essas linhas não podem ser reaplicadas com segurança, por exemplo se houver um `;` nelas.
- **A tela não fica mais preta por um instante quando o papel de parede do dia muda.**
- **A central de notificações não trava mais com um histórico longo.** Ela atualiza só as notificações que mudaram; com 200 notificações com imagens grandes, abriu em cerca de 0,3 s, contra 1,4 s antes, no nosso teste.
- **Telas: o resgate para quando todas as telas estão desligadas agora também funciona numa tela que recusa o modo preferido.** Ele tenta modos menores, um por um, e 1280x800 por último.
- **Área de transferência: quando as ferramentas dela falham ao guardar algo que você copiou, o log agora diz o motivo.** Um conteúdo com mais de 5 MB continua fora do histórico, sem aviso.

## 0.2.1 — 2026-12-07

Uma versão de escolhas: o tema ganha cantos retos e uma opacidade única para os componentes, o Telas ganha VRR e tearing por monitor, o seu arquivo do Sway passa a valer sobre as Configurações, outros apps podem seguir o tema, e o lançador ganha ações de sessão e um fundo escurecido.

### Como atualizar

- **Da 0.2.0, da 0.2.0.1 ou da 0.2.0.2:** `sudo apt upgrade` ou `pacman -Syu`. De uma versão anterior, leia as notas da 0.2.0 abaixo.
- **O seu arquivo do Sway agora é o `99-local.conf`, lido por último.** No primeiro login o `50-local.conf` é renomeado, com o conteúdo intacto, e uma notificação diz uma vez quais linhas passam a valer. Uma linha antiga de tela, teclado ou mouse nele agora vale sobre o que você escolheu nas Configurações ou no Telas, então um modo de monitor ou o teclado pode mudar nesse login. Um arquivo seu com número entre os dois (por exemplo `70-meu.conf`) deixa de valer sobre ele.
- **Até a 0.2.0.2, o kitty e o herdr seguiam o tema sozinhos; agora, só com o interruptor deles ligado** (no app Tema, ou `swaydesk-theme apps kitty on` / `swaydesk-theme apps herdr on`).
- **A tela de login agora usa sempre o seu próprio destaque** (o padrão, ou o de `/etc/swaydesk-greeter/config.toml`), não o de cada conta. A mudança aparece na próxima vez que a tela de login iniciar; um valor gravado antes fica sem ser lido no arquivo da conta no AccountsService.

### Segurança

- **A tela de login não lê mais um destaque por usuário,** e nenhum script de manutenção reinicia o accounts-daemon: menos superfície na única tela que roda antes do login.

### Novo

- **Ações de sessão no lançador.** Digite Bloquear, Sair, Suspender, Reiniciar ou Desligar no lançador ou na busca da grade de apps. Sair, reiniciar e desligar perguntam antes e esperam o seu clique.
- **O lançador escurece a tela atrás dele** (a barra e o dock também), como a grade de apps, e um clique fora o fecha. No SwayFX o escurecimento não tem desfoque.
- **Telas: VRR e tearing por monitor.** Cada tela tem uma chave de Sincronização adaptativa (VRR) e uma de Cortes na imagem (tearing), as duas desligadas por padrão.
- **Outros apps podem seguir o tema,** com um interruptor por app instalado no app Tema ou com `swaydesk-theme apps <app> on|off`: kitty, herdr, Alacritty, Ghostty, WezTerm, foot e btop. Todos começam desligados. Eles recebem uma paleta de terminal com 16 cores, feita a partir do estilo e do destaque, e desligar remove só o que o tema acrescentou. No WezTerm, o Swaydesk grava o esquema de cores e mostra a linha a pôr na sua configuração. Depois de atualizar o foot, até o próximo login (ou Aplicar), janelas novas dele podem mostrar um erro de configuração.
- **Tema: cantos retos e uma opacidade para os componentes.** Uma seção Componentes no app Tema (e em Configurações → Aparência) tem um interruptor de Cantos retos e um de A mesma opacidade em todos os componentes, com um controle de 80 a 100 %. Eles gravam as chaves `corners` e `component_opacity`, que você também pode pôr à mão. O lançador acompanha os cantos; as cores dele ficam fora da opacidade. Texto e ícones coloridos clareiam só até 3:1 de contraste, para a cor continuar significando algo.
- **Um perfil de atalhos "Sway",** com as teclas da configuração padrão do Sway (H/J/K/L e as setas, Super+Shift+número sem seguir, o modo de redimensionar, o scratchpad). Ele tem 9 áreas de trabalho, então a área 10 do Sway (Super+0) fica de fora.
- **As teclas Pause e Stop de mídia,** como na configuração padrão do Sway, também com a tela bloqueada.
- **Popup de áudio: um aviso quando o perfil de uma placa desliga o microfone,** com um botão Ligar. Nada muda sozinho.
- **Nomes de acessibilidade:** popups, menus, interruptores, controles deslizantes e campos de login ganharam nomes para o leitor de tela. A tela de bloqueio e a janela de senha do iwd continuam sem acessibilidade, e a tela de login também.
- **O CachyOS entra na lista de distribuições testadas.** Ele já vem com o jack2, então deixe o `pipewire-jack` fora do comando de instalação do Arch ali.

### Mudou

- **O seu arquivo do Sway é o 99-local.conf, lido por último,** e vale sobre as Configurações (Teclado, Mouse e touchpad) e o Telas; os painéis mostram quais linhas dele valem. O Telas reaplica as suas linhas de tela depois de cada checagem de perfil, então elas também valem ao recarregar e ao plugar um monitor. O teclado do sistema tem arquivo próprio, `10-system-keyboard.conf`, regravado a cada login (um bloco de teclado intacto sai do seu arquivo; um editado fica).
- **Configurações → Desktop: os interruptores de Dock, Grade de apps, Alternador de janelas e OSD agem na hora,** sem esperar o próximo login.
- **As Configurações listam só os perfis de atalhos instalados.** O perfil em uso continua selecionado, com um aviso que diz o pacote que o traz se o arquivo dele faltar.
- **Método de entrada: o ícone do fcitx5 na bandeja some** (o Sway troca o layout, e o ícone não listava os layouts da central de Configurações); as configurações dele continuam na grade de apps, e a ISO do Arch agora traz o `fcitx5-configtool`.
- **As entradas Captura de tela e Gravar tela não citam mais um atalho,** que muda de perfil para perfil.
- **O popup de rede mantém a acessibilidade quando o NetworkManager está rodando;** ele a desliga só para ser o agente de senha do iwd.
- **Os avisos de configuração começam com o nome do programa e terminam com o arquivo** (`<programa>: config: … (<arquivo>)`), saem uma vez por processo, e as consultas que os scripts da sessão fazem no login (`get`, `enabled`, `waybar`) não os imprimem mais.

### Corrigido

- **Tela de bloqueio com duas telas: uma senha para todas.** O que você digita aparece em todas as telas e o botão de qualquer uma envia; antes, o teclado ficava na primeira tela.
- **Uma tela plugada ou religada com o computador bloqueado ganha o fundo** no bloqueio em Python (Debian 13, Ubuntu); ela ficava cinza.
- **O servidor de notificações recusa um argumento desconhecido,** em vez de iniciar um segundo daemon que esperava o nome no barramento para sempre.

## 0.2.0.2 — 2026-12-05

Correções sobre a 0.2.0.1 para máquinas que também têm o KDE ou o JACK: a carteira do KDE abre com a senha do login, o KDE não mostra mais um segundo ícone de Bluetooth e, no Arch, um jack2 instalado fica.

### Como atualizar

- **Da 0.2.0 ou da 0.2.0.1:** `sudo apt upgrade` ou `pacman -Syu`. De uma versão anterior, leia as notas da 0.2.0 abaixo.

### Mudou

- **No Arch, o comando de instalação agora também nomeia o `pipewire-pulse`,** de que a gravação com som precisa.

### Corrigido

- **A carteira do KDE abre com a senha do login na sessão do Swaydesk,** sem pedir de novo, como no Plasma (com o kwallet-pam instalado).
- **O KDE não mostra mais um segundo ícone de Bluetooth:** o applet do blueman é pulado ali quando o Bluetooth do próprio KDE (o bluedevil) está instalado. Para manter o blueman no KDE, copie `/etc/xdg/autostart/blueman.desktop` para `~/.config/autostart/`. O GNOME não muda.
- **No Arch, um jack2 instalado fica com o Swaydesk:** o `swaydesk-desktop` agora depende de qualquer provedor do JACK em vez do `pipewire-jack`, e do `pipewire-audio`. Uma instalação nova pela ISO ou pelo comando das instruções continua com o `pipewire-jack`.

## 0.2.0.1 — 2026-12-04

Correções sobre a 0.2.0: os campos de senha da tela de bloqueio e do popup de rede, a tela que ficava preta depois da inatividade no Arch, a tela de bloqueio por mouse, toque e teclado virtual, e um ícone próprio para o Telas.

### Como atualizar

- **Da 0.2.0:** `sudo apt upgrade` ou `pacman -Syu`. De uma versão anterior, leia as notas da 0.2.0 abaixo.

### Segurança

- **A tela de bloqueio e o popup de rede abrem sem o barramento de acessibilidade,** e os campos de senha ficam fora dele. Por enquanto, o leitor de tela não funciona nessas janelas.

### Novo

- **Tela de bloqueio: um botão "Desbloquear"** para mouse e toque.

### Mudou

- **O Telas ganhou um ícone próprio,** um monitor aceso, mais fácil de ver na dock e na grade de apps.

### Corrigido

- **A tela volta a acender depois de apagar por inatividade** no Arch com o Sway 1.12: o primeiro "power on" podia se perder, então o Swaydesk agora confere as telas e o manda de novo, também com a sessão bloqueada (testado em máquinas virtuais, não em hardware real).
- **No Debian 13, o Enter de um teclado virtual agora envia a senha** na tela de bloqueio (testado com o wtype).

## 0.2.0 — 2026-11-28

O Swaydesk agora tem uma Central de Configurações: uma janela só, com um painel para cada parte do desktop, do teclado e do mouse aos tempos de inatividade, aos apps padrão e ao idioma. O Tema do Desktop e o Telas viram dois dos painéis dela e continuam também como apps separados.

### Como atualizar

- **Da 0.1.8, da 0.1.9 ou da 0.1.10: `sudo apt upgrade`**, o app de Programas ou `pacman -Syu`. Um `apt-get upgrade` simples lista os pacotes do Swaydesk como não atualizados, porque o desktop completo agora traz um pacote novo, o `swaydesk-settings`.
- **Da 0.1.6 ou da 0.1.7:** no Debian e no Ubuntu, atualize com `sudo apt full-upgrade` e leia as notas da 0.1.10, da 0.1.8 e da 0.1.7 abaixo. No Arch, o `pacman -Syu` pergunta "Replace swaydesk-scripts with swaydesk-common?": responda que sim.
- **O desktop completo ganha a Central sozinho.** O `swaydesk-desktop` e o grupo `swaydesk-apps` agora trazem o `swaydesk-settings`. Com só alguns componentes, instale com `sudo apt install swaydesk-settings` ou `sudo pacman -S swaydesk-settings`.

### Novo

- **A Central de Configurações** (`swaydesk-settings`, **Configurações** na grade de apps). Uma janela só, com os painéis numa barra lateral.
  - **Aparência:** a página do Tema do Desktop: cor de destaque, claro ou escuro, ícones e tamanho do cursor.
  - **Telas:** a página do Telas, com o mapa, o Aplicar com a volta em 15 segundos e os perfis.
  - **Teclado:** os layouts e a ordem deles, a tecla que troca de layout, o atraso e a taxa de repetição e o Num Lock no login. A primeira linha é o teclado do sistema, e acrescentar um layout o mantém. **Usar o teclado do sistema** volta a ele, e a tela de login sempre o usa.
  - **Mouse e touchpad:** a velocidade, a rolagem natural e a mão esquerda; com um touchpad, também tocar para clicar e desligar ao digitar.
  - **Energia e bloqueio:** quando bloquear, apagar a tela e suspender (na bateria), de Nunca a 60 minutos, aplicados na hora. Com o power-profiles-daemon rodando, também o perfil de energia.
  - **Desktop:** liga e desliga os componentes da sessão e os módulos da barra, e escolhe o perfil de atalhos. Mostra o que o `/etc/swaydesk/config.toml` do sistema define e quais componentes não estão instalados, e diz quando cada mudança vale.
  - **Apps padrão:** o navegador, o e-mail, o editor de texto e os apps de imagens, PDF, vídeo e música, e também o gerenciador de arquivos e o terminal.
  - **Região:** o idioma (no próximo login), a cidade da previsão do tempo e o país dos feriados.
  - **Sobre:** o sistema e o hardware, com **Copiar informações** para relatar um problema. O texto copiado vem em inglês e sem o nome do aparelho; o `swaydesk-settings --about` imprime o mesmo relato.
  - **Rede, Bluetooth e Som** aparecem com o programa deles instalado (`nm-connection-editor`, `blueman-manager`, `pavucontrol`) e o abrem. Sem o programa, o `swaydesk-settings --panel network` diz qual pacote instalar na sua distribuição (o `network-manager-gnome` no Debian e no Ubuntu, por exemplo).
- **Onde ela aparece:** com a Central instalada, **Configurações** aparece na ponta direita do rodapé do popup Sistema e como o primeiro cartão da aba "Usando o Swaydesk" do app Ajuda. Cada painel também tem uma entrada própria no menu (Teclado, Mouse e touchpad, Energia e bloqueio, Desktop, Apps padrão, Região, Sobre), fora das páginas da grade de apps e achada pela busca dela. Numa sessão do Sway, os ícones do Tema do Desktop e do Telas abrem o painel deles na Central; sem ela, abrem as próprias janelas, como antes.
- **Abrir um painel direto:** `swaydesk-settings --panel keyboard`, por exemplo, ou pelas ações da entrada no menu. Outros nomes também valem (`theme`, `screens`, `touchpad`). Com a janela já aberta, o painel aparece nela. O `man swaydesk-settings` lista cada painel e o que ele grava.
- **O Tema do Desktop e o Telas continuam apps separados**, com a sua janela e o seu pacote. A Central não depende deles: os painéis deles aparecem quando estão instalados. Cada app continua funcionando sem a Central.
- **Os painéis Teclado e Mouse e touchpad aplicam cada mudança na hora** e gravam só as chaves mudadas, em `~/.config/sway/config.d/80-input.conf`. Mudar a taxa de repetição não volta ao primeiro layout. O Num Lock vale no próximo login. Um ajuste para um dispositivo só no seu config do Sway continua valendo para ele, e o painel diz qual é. Num Sway puro, se o seu config não lê essa pasta, o painel mostra a linha `include` para acrescentar.
- **Os efeitos do SwayFX na Aparência.** No SwayFX, a página Aparência (no Tema do Desktop e na Central) tem uma seção de efeitos: cantos arredondados, desfoque, sombras, desfoque das camadas, o escurecimento das janelas inativas e, no SwayFX 0.6 ou mais novo, as animações. Eles vêm do `[effects]` do `config.toml` e valem enquanto você muda, sem o Aplicar. O `sway-theme effects` lista e muda os efeitos pela linha de comando. No Sway puro, a seção não aparece.
- **A Central na dock.** A dock de um usuário novo agora fixa a Central de Configurações depois do terminal; docks que já existem ficam com os seus fixados (fixe pelo menu da dock, ou com `swaydesk-dock pin org.swaydesktop.Settings`). Na ISO live, a dock fixa também Tema do Desktop, Telas, Ajuda, Captura de Tela e Gravar Tela, antes do instalador.
- **Escolha o terminal.** A chave nova `terminal` do `config.toml`, que também se escolhe em **Apps padrão**, é a que o Ctrl+Alt+T, a tecla do Yazi e os apps de terminal abertos pela grade usam. Vazia, é o kitty, como antes. Sem o kitty, vale o primeiro instalado entre foot, alacritty, ptyxis, kgx, konsole e xfce4-terminal. Um terminal escolhido que não está instalado abre o kitty, com um aviso no log. Sem nenhum deles, abre o terminal do próprio sistema (`xdg-terminal-exec` ou `x-terminal-emulator`).
- **Os seus arquivos mantêm os comentários.** A Central grava só as chaves que você muda no `~/.config/swaydesk/config.toml` e no `~/.config/mimeapps.list`. Um valor que a config recusaria nunca é gravado. Um campo vazio tira a chave, e volta o padrão.

### Mudou

- **O `swaydesk-apps` agora traz também a Central**, e o `swaydesk-desktop` também.
- **O `swaydesk-settings` se instala sozinho.** No Debian e no Ubuntu, ele recomenda o `swaydesk-theme-tool`, o `swaydesk-displays` e o `swaydesk-caffeine` (para os painéis Aparência, Telas e Energia e bloqueio) e o `pci.ids` (os nomes das placas de vídeo no Sobre), e sugere as ferramentas de rede, Bluetooth e som e o power-profiles-daemon. No Arch, cada um é uma dependência opcional com o nome do seu painel.
- **Apps padrão mostra os nomes dos apps no idioma da config.** Quando ele é diferente do da sessão, um app traduzido só pelos pacotes de idioma da distribuição (no Ubuntu) aparece com o nome sem tradução.
- **A Aparência diz quando nada foi aplicado ainda.** Num Sway puro em que nenhum tema foi aplicado, a página (no Tema do Desktop e na Central) descrevia o padrão como se fosse o visual atual. Agora ela diz "Nada aplicado ainda: o desktop mantém a aparência atual até você clicar em Aplicar".

### Corrigido

- **O Aplicar do Tema do Desktop sem o `gsettings-desktop-schemas`.** Sem esse pacote recomendado, o Aplicar mostrava "Não foi possível atualizar: tema no dconf (gsettings)", embora ninguém leia essas chaves nesse caso. Agora ele pula esse passo e aplica o resto. Com os schemas, uma falha de verdade continua aparecendo, agora com a causa. Sem tema de ícones, o resumo diz "(nenhum)" em vez de "?".
- **A Central roda do caminho onde foi achada.** O link do popup Sistema e as entradas do Tema do Desktop e do Telas rodavam o `swaydesk-settings` pelo nome, e uma pasta relativa como `.` no começo do seu `PATH` podia rodar outro programa com esse nome da pasta atual. Agora elas rodam o arquivo da pasta do sistema (`/usr/bin/swaydesk-settings`) que a verificação achou.
- **Os leitores de tela dão nome a mais controles:** os botões Claro e Escuro do Tema do Desktop, os botões só com ícone (o de voltar do Tema do Desktop, o Usar o padrão da Central e os botões dos layouts do Teclado), os interruptores e os campos numéricos da Central e do Telas, e, no Tema do Desktop em Python, o interruptor da cor do papel de parede e o botão de fechar da barra de aviso.

### Limitações conhecidas

- No Ubuntu, trocar o tema pode mostrar uma notificação do sistema que oferece instalar os temas dos apps em snap. A senha só é pedida se você aceitar ou clicar na notificação, e o tema vale para todo o resto sem isso.
- **No Arch com o Sway 1.12, a tela pode ficar preta depois de desligar por inatividade**, porque o primeiro "power on" não pega (visto numa VM QEMU; não confirmado em hardware real). Rode `swaymsg "output * power on"` num terminal ou pelo SSH para trazê-la de volta. Corrigido na 0.2.0.1.

## 0.1.10 — 2026-11-27

Um tema de cursor à sua escolha, com o Bibata como cursor padrão no Debian e no Ubuntu, e uma rodada de correções: uma captura por vez, os apps GTK 4 de terceiros escuros no Debian 13, o popup de rede num PC sem Wi-Fi e os switches que mantêm o visual de um tema Mint-Y. O pacote de transição vazio `swaydesk-scripts` sai, e o site passa para https://swaydesk.org.

### Atualização

- **Da 0.1.8 ou 0.1.9:** `sudo apt upgrade` ou `pacman -Syu`. O `apt-get upgrade` puro deixa os pacotes do Swaydesk sem atualizar, porque a 0.1.10 traz um pacote novo, o `bibata-cursor-theme`. No Arch, o `pacman -Syu` pergunta "Replace swaydesk-scripts with swaydesk-common?": responda sim. No Debian e no Ubuntu, o `swaydesk-scripts` continua instalado, vazio, e você pode removê-lo com `sudo apt remove swaydesk-scripts`.
- **Da 0.1.6 ou 0.1.7:** no Debian e no Ubuntu, atualize com `sudo apt full-upgrade`. O `apt upgrade` lista todos os pacotes do Swaydesk em "Not upgrading" e sai sem erro, porque o `swaydesk-scripts` precisa ser removido. Depois, leia as notas da 0.1.8 e da 0.1.7 abaixo.

### Mudanças

- **Um tema de cursor à sua escolha.** A nova chave `cursor_theme`, no topo do `config.toml`, escolhe qualquer tema de cursor instalado (uma pasta com `cursors/`). O `swaydesk-desktop-config apply` e o app Tema a aplicam na hora: o cursor do Sway, as configurações do GTK, o `gsettings` e o `XCURSOR_THEME` da sessão. Sem a chave, fica o cursor automático: o Bibata Modern Classic no Debian e no Ubuntu, o Capitaine no Arch. Um tema que não está instalado só gera um aviso. Tirar a chave traz de volta o automático, a não ser que você tenha posto o cursor por outro caminho. Uma linha `seat … xcursor_theme` sua em `~/.config/sway/config.d` continua valendo, e o apply avisa.
- **O Bibata no Debian e no Ubuntu.** O `swaydesk-desktop` agora recomenda o `bibata-cursor-theme`, que está no Debian 13, no Debian testing e no Ubuntu 26.04. As instalações novas e as atualizações ficam com o cursor Bibata da sessão em vez do padrão do Xcursor.
- **O `swaydesk-scripts` saiu.** O pacote de transição vazio da 0.1.7 saiu na 0.1.10, antes da 0.2.0 que as notas da 0.1.8 anunciavam. O `swaydesk-common` fica no lugar dele: no Arch, o `pacman -Syu` o substitui; no Debian e no Ubuntu, ele é removido vindo da 0.1.6 ou 0.1.7 e fica como um pacote vazio vindo da 0.1.8 ou 0.1.9.
- **O site agora é https://swaydesk.org;** o endereço antigo redireciona. A página dos pacotes, os links dos snippets e a identidade visual do instalador apontam para lá.

### Correções

- **Uma captura ou gravação por vez.** Um segundo Print enquanto você ainda escolhe a área não faz nada, em vez de abrir outra seleção. A tecla de gravação durante uma gravação só mostra um aviso. Uma captura durante a gravação continua funcionando.
- **Os apps GTK 4 ficam escuros com o adw-gtk3-dark no Debian 13.** O Controle de Volume (pavucontrol) e os outros apps GTK 4 sem libadwaita abriam claros no estilo escuro, com o GTK anterior ao 4.20. A correção está no `adw-gtk-theme` 6.5-2, nos repositórios do Debian e do Ubuntu; no Ubuntu 26.04 e no Arch eles já ficavam escuros.
- **O popup de rede num PC sem placa de Wi-Fi** mostra o Wi-Fi como indisponível ("Nenhuma placa de Wi-Fi") em vez de um switch que não fazia nada. Uma placa conectada depois funciona sem reabrir o popup.
- **Os switches mantêm o visual de um tema Mint-Y.** Com um tema Mint-Y (como o Mint-Y-Dark-Orange), um switch ligado, como o "Usar a cor do papel de parede" do app Tema ou o "Ligada" de Monitores, aparecia com uma caixa quadrada na cor de destaque em volta da pílula do Mint-Y. Agora fica a pílula. Os outros temas continuam com o switch na cor de destaque, e o radio marcado é redondo em qualquer tema.
- **O `swaydesk-desktop-config apply` só sugere reiniciar os componentes instalados.** Num Sway puro com um só app do Swaydesk, não fala mais da grade de apps, da dock, do Waybar e de outros que você não tem.
- **O aviso de atualizações do Ubuntu mostra o ícone na bandeja.** Era um espaço vazio na barra com o Papirus; o `swaydesk-common` traz o ícone `system-software-update-symbolic` que faltava, como reserva.
- **Os avisos da config saem uma vez só.** Uma chave inválida no `config.toml` (por exemplo, um `cursor_theme` errado) saía duas vezes no `swaydesk-desktop-config apply`, e a dock, os popups da barra e os outros componentes a repetiam no log da sessão a cada leitura da config (a dock, a cada reload). Cada aviso agora aparece uma vez por execução do programa; um aviso novo ou diferente continua aparecendo.

## 0.1.9 — 2026-11-26

A cor de destaque chega aos widgets de todos os apps do Swaydesk, as abas do Sway e a tela de login passam a segui-la, e mais uma rodada de correções: o clima segue uma cidade nova na hora, o app Telas desfaz uma configuração que você não confirmou mesmo que o app não abra de novo, e os arquivos que o Swaydesk gera passam a ter um cabeçalho em inglês.

### Atualizando

- **Da 0.1.8: nada a fazer.** `apt upgrade`, o app de Programas ou `pacman -Syu`.
- **Da 0.1.6 ou da 0.1.7:** leia antes as notas da 0.1.8 e da 0.1.7, abaixo.

### Mudou

- **A cor de destaque está nos widgets de todos os apps do Swaydesk.** Os interruptores, os botões principais, as caixas de seleção, os controles deslizantes, as linhas selecionadas e o contorno do foco no app Telas, na dock, nas notificações, na tela de bloqueio e nos outros apps do Swaydesk ficavam no azul do GTK, qualquer que fosse o destaque; agora seguem o destaque do app Tema. Um `~/.config/gtk-4.0/gtk.css` seu continua valendo.
- **O app Tema mostra o estilo em uso na cor de destaque.** O botão Escuro ou Claro selecionado é pintado no destaque, em qualquer tema.
- **As abas do Sway parecem abas.** As barras de título dos grupos em abas e empilhados ficaram mais altas, com o título no centro, em seminegrito e com um contorno fino em cada uma. Elas têm três níveis tirados do destaque: a aba com o foco no destaque, a visível de um grupo sem foco num tom mais escuro (mais claro, com um tema claro), e as outras em cinza, com o texto apagado. As bordas das janelas não mudam. No Sway puro, o `swaydesk-theme-tool` traz o mesmo visual no trecho opcional `50-swaydesk-theme-tool.conf`.
- **A tela de login segue o destaque de cada usuário.** Com uma conta escolhida, o `swaydesk-greeter` mostra a cor que aquele usuário escolheu no app Tema, lida do AccountsService: o `swaydesk-common` instala uma pequena interface de extensão, e o `swaydesk-desktop-config` grava a cor ali sempre que ela muda e a cada login. Cada usuário só muda a própria. Sem o `accountsservice`, ou em "Outro usuário…", a tela fica com a cor do `/etc/swaydesk-greeter/config.toml`. A instalação do `swaydesk-common` reinicia o `accounts-daemon`, que só lê interfaces novas ao subir; a lista de usuários da tela de login continua.
- **Os arquivos que o Swaydesk gera têm um cabeçalho em inglês:** uma linha `Generated by sway-desktop-config: …` no lugar da em português, no `settings.ini` do GTK, no qt5ct/qt6ct, nos trechos do `config.d` do Sway, no `sway-mimeapps.list`, na configuração da Waybar e no `gtk.css` da cor de destaque. O cabeçalho antigo continua reconhecido: os arquivos de versões anteriores são reescritos com o novo, e um arquivo sem nenhum dos dois continua intocado. Depois de voltar para a 0.1.8 ou anterior, essas versões tratam os arquivos em inglês como seus e param de atualizá-los.

### Corrigido

- **O clima segue uma cidade nova na hora.** Depois de mudar o `weather_location` no `config.toml`, o ícone da barra e o popup mostravam o lugar antigo por até 15 minutos. Sem rede, aparece o marcador de espera, e não a cidade antiga.
- **O app Telas desfaz uma configuração que você não confirmou, mesmo que o app não abra de novo.** Na 0.1.8, uma configuração deixada sem confirmar quando o app era morto ou a sessão acabava só era desfeita na próxima abertura do app. Agora o serviço de perfis a desfaz no login, quando uma tela é ligada ou desligada, num reload do Sway e antes de aplicar um perfil.
- **O aviso de atualizações no Arch esquece as que já foram instaladas.** Depois de atualizar e reiniciar, a barra mostrava as atualizações que você tinha acabado de instalar até a próxima verificação. No login, a lista guardada agora é conferida com as versões instaladas, sem rede, e a primeira verificação vem 30 s depois do login, não 5 minutos.
- **Aplicar um tema não acusa mais falha no herdr quando ele não está aberto.** A cor nova é gravada, e o herdr a lê no próximo início; um herdr aberto continua sendo recarregado, e um reload que falha (por exemplo, com o config do herdr quebrado) agora é avisado, mesmo com o herdr saindo com sucesso.
- **Telas e Ajuda ficam escuros com o adw-gtk3-dark no Debian 13,** e as janelas do Swaydesk seguem uma troca de tema enquanto estão abertas: Telas, Ajuda e a própria janela do app Tema ficavam no tema com que abriram.
- **Texto claro nos popups escuros com o adw-gtk3-dark no Debian 13.** Os cartões das notificações, o calendário e as outras superfícies sempre escuras (os popups da barra, a dock, os avisos, a grade de apps, o OSD, o Alt+Tab) mostravam parte do texto e dos ícones em preto sobre o fundo escuro.
- **As dicas de reinício depois do `swaydesk-desktop-config apply` funcionam numa instalação por pacotes.** Elas citavam os scripts dos dotfiles (`~/.local/bin/…`), que a instalação por pacotes não tem. Na sessão do Swaydesk, agora dão o `sway-waybar restart` e um comando ao qual a sessão responde reabrindo a grade de apps e o OSD; no Sway puro, as units dos snippets opcionais.
- **Sem aviso da Waybar no Sway puro sem Waybar.** O `swaydesk-desktop-config generate`, que o app Tema roda, mostrava `waybar config not generated: … No such file or directory` quando não havia nenhuma configuração da Waybar. Agora ele pula a barra sem avisar, e continua avisando quando existe uma configuração da Waybar que não dá para usar.
- **O `swaydesk-common` depende do `hicolor-icon-theme`.** Ele instala os ícones do desktop em `/usr/share/icons/hicolor`, e sem o índice desse tema o GTK não procura lá: num sistema mínimo, os ícones faltavam. No Arch, cada pacote também depende das bibliotecas que usa, como o `glibc` e o `libgcc`.

## 0.1.8 — 2026-11-26

Um clique no aviso de captura ou de gravação abre o arquivo, e as imagens de instalação abrem fotos no Loupe e PDFs no Papers. Os apps abertos pela dock e pela grade de apps agora rodam no seu próprio escopo do systemd, todo programa do Swaydesk responde a `--help` e `--version`, e os campos de busca vêm em três tamanhos.

### Atualizando

- **Da 0.1.7: nada a fazer.** `apt upgrade`, o app de Programas ou `pacman -Syu`.
- **Da 0.1.6:** leia antes as notas da 0.1.7, abaixo. No Debian e no Ubuntu, atualize com o `apt upgrade` ou o `apt full-upgrade`, não com o `apt-get upgrade`; no Arch, com um `pacman -Syu` completo.
- **O `swaydesk-scripts` não segura mais nada.** Este pacote de transição, vazio, agora aceita qualquer versão do `swaydesk-common`: quando ele sair do repositório na 0.2.0, uma cópia que ficou instalada não prende os outros pacotes na 0.1.8. Você pode removê-lo quando quiser; removê-lo não desinstala nada.

### Novo

- **Um clique no aviso de captura ou de gravação abre o arquivo** no app padrão, no aviso ou depois, na central de notificações. Os avisos agora vêm do "Swaydesk", não do "notify-send". Para isso, no Debian e no Ubuntu o `swaydesk-capture` recomenda o `xdg-utils` e a `libglib2.0-bin` (o gdbus); no Arch, o `xdg-utils` é uma dependência opcional.
- **Imagens de instalação: Loupe e Papers** são os visualizadores padrão de imagens e de PDF numa instalação nova pelas imagens do Debian 13 e do Arch. Os pacotes não mudam, e o app que você escolhe no "Abrir com" ou com o `xdg-mime default` continua vencendo.
- **Cada app aberto pela dock ou pela grade de apps ganha seu próprio escopo do systemd** (`app-swaydesk-….scope` no `app.slice`), como no GNOME e no KDE. Reiniciar a dock ou a grade não lista mais os apps delas como processos que sobraram, e os apps continuam abertos.
- **`--help` e `--version` em todo programa do Swaydesk**, sem tela: o `--version` mostra o programa e a versão do pacote, e o `--help`, o uso. Antes, nenhum tinha `--version`, e a maioria abria uma janela ou esperava a tela.
- **O portal da cor de destaque no Sway puro.** O `swaydesk-portal` traz um `sway-portals.conf` opcional em `/usr/share/swaydesk/xdg-desktop-portal/`: copie-o para `~/.config/xdg-desktop-portal/` (ele diz o que precisa) e os apps que pedem a cor de destaque ao portal recebem a do Swaydesk. O compartilhamento de tela, as capturas e o bloqueio de inatividade continuam funcionando como com o arquivo do próprio Sway. Nada liga sozinho; na sessão do Swaydesk, nada muda.

### Mudou

- **Os campos de busca vêm em três tamanhos:** grande na grade de apps, normal no app Tema do Desktop e na Ajuda, e compacto no popup da área de transferência. A 0.1.7 deu a todos o tamanho do lançador, grande demais fora dele.
- **O bloco do teclado do sistema** no `~/.config/sway/config.d/50-local.conf` tem um cabeçalho na língua da sua sessão que diz o que ele faz: segue o teclado do sistema a cada login até você editá-lo. Um bloco que já existe ganha o cabeçalho novo no próximo login.
- **As descrições dos pacotes e as páginas de manual** agora dizem o que os pacotes fazem: o `swaydesk-portal` dá só a cor de destaque, o `swaydesk-network` pede a senha do Wi-Fi ele mesmo só com o iwd, o `swaydesk-keyring` só age onde o gnome-keyring precisa (Debian 13), e o `swaydesk-desktop-config(1)` documenta o comando `keys`.

### Corrigido

- **Um `true` para um módulo da barra** no seu `config.toml` (`[enabled.bar] weather = true`) agora vence um `false` no `/etc/swaydesk/config.toml` do sistema. O módulo ficava escondido.
- **A Ajuda mostra "Mostrar esta ajuda" uma vez só**, com Super+F1 e Super+/. Eram duas linhas.
- **O Telas desfaz um layout que você não confirmou** quando o app some enquanto pergunta "Manter estas configurações das telas?": fechado, encerrado ou morto (aí, na próxima vez que abrir). O layout não confirmado, que pode ser uma tela preta ou a escala errada, ficava na tela.

## 0.1.7 — 2026-11-24

Cada componente do Swaydesk agora é um pacote próprio: dá para instalar só os que você quer no Sway puro, e iniciá-los com um serviço de usuário ou um trecho do Sway. Também: um campo de busca só em todo o desktop, no modelo do lançador, e, no Arch, o ç no AltGr+, no console. O Tema do Desktop também escolhe o tamanho do cursor, e o `swaydesk-lock` bloqueia a tela sozinho.

### Atualizando da 0.1.6

- **Debian e Ubuntu: atualize com o `apt upgrade`, o `apt full-upgrade` ou o app de Programas.** Esta versão traz pacotes novos, e o `apt-get upgrade` nunca instala pacote novo: com ele, os pacotes do Swaydesk ficariam na 0.1.6.
- **Debian e Ubuntu: atualize pelo repositório, não com alguns `.deb` da 0.1.7.** Instalar só alguns dos pacotes novos sobre a 0.1.6 (por exemplo, o `swaydesk-common` e o `swaydesk-caffeine` de arquivos locais) faz o apt remover o `swaydesk-widgets` e o `swaydesk-scripts` da 0.1.6, cujos arquivos os novos tomam; ele os lista em "REMOVED" antes de perguntar. Atualizar todos os pacotes pelo repositório não remove nada.
- **Numa instalação completa, nada a fazer.** O `swaydesk-desktop` traz todos os componentes, como antes. O `swaydesk-widgets`, o `swaydesk-theme` e o `swaydesk-session` viram metapacotes vazios que trazem os mesmos componentes, e a atualização mantém tudo.
- **Se você chama o `sway-lock`, o `sway-shot` ou o `sway-rec` no seu próprio config do Sway**, sem o desktop completo, instale o `swaydesk-lock` ou o `swaydesk-capture`; para o `sway-osd` (as teclas de volume e brilho), o `swaydesk-osd`. Cada script auxiliar, e cada ícone da barra, agora vai no pacote do componente que o usa. Atualizar um sistema que tinha só um componente (a grade de apps, por exemplo) mantém os scripts dele e tira os que ele nunca usou.
- **O `swaydesk-scripts` agora é um pacote de transição, vazio, e sai na 0.2.0.** Você já pode removê-lo. Removê-lo não desinstala nada. Se você o instalou sozinho, instale os componentes cujos scripts você usa: `swaydesk-lock`, `swaydesk-capture`, `swaydesk-drawer`, `swaydesk-caffeine` ou `swaydesk-osd`.
- **O `swaydesk-lock` sozinho não bloqueia a tela por inatividade.** No Sway puro (ou em outra sessão), ligue-o a uma tecla e deixe o seu próprio swayidle chamá-lo, por exemplo:
  `bindsym Ctrl+Alt+l exec swaydesk-lock`
  `exec swayidle -w timeout 600 swaydesk-lock before-sleep swaydesk-lock`
  Ou inclua o trecho do bloqueio, que tem as duas linhas: `include /usr/share/swaydesk/sway/config.d/50-swaydesk-lock.conf`. Na sessão do Swaydesk, nada muda.
- **Arch: atualize com um `pacman -Syu` completo.** Nesta versão, arquivos passam de um pacote do Swaydesk para outro, e um pacote só da 0.1.7 instalado sobre a 0.1.6 (`pacman -S swaydesk-dock`) para com "conflicting files".
- **Arch: o `swaydesk-desktop` agora pede o paku 0.3.2 ou mais novo.** O paku agora traz o `archlinux-contrib` por conta própria. Se você segura o paku no 0.3.0 ou no 0.3.1 (`IgnorePkg`), deixe-o atualizar antes. Senão, o `swaydesk-desktop` não atualiza.

### Novo

- **Um pacote por componente.**
  - **Itens da barra:** `swaydesk-calendar`, `-weather`, `-audio`, `-network`, `-bluetooth`, `-battery`, `-brightness`, `-caffeine`, `-system`, `-media`, `-clipboard`, `-osd` (o indicador de volume e brilho) e `-language`.
  - **Troca de janelas:** `swaydesk-switcher`.
  - **Apps:** `swaydesk-theme-app` (Tema do Desktop), `-displays`, `-help` e `-capture`.
  - **Sessão:** `swaydesk-session-menu`, `-lock`, `-keyring` e `-sessionmgr`.
  - **Ferramentas de tema:** `swaydesk-theme-tool` e `swaydesk-portal`.
  - **Grupos:** o `swaydesk-bar` traz todos os itens da barra; o `swaydesk-apps` traz os quatro apps.
  - Cada pacote traz só o que precisa. A grade de apps sozinha não puxa mais um gerenciador de arquivos (ela só o sugere) nem o Python. Só o calendário traz o Python, para os feriados; no Debian e no Ubuntu, também a versão GTK 3 da tela de bloqueio. O painel de captura (`swaydesk-capture`) agora depende do grim, do slurp e do jq, que toda captura usa.
- **A dock instalada sozinha começa com o gerenciador de arquivos e um terminal**, em vez de vazia. Ela não grava o arquivo dos fixados até você mudá-los, e um terminal instalado depois aparece sozinho.
- **Serviços de usuário para os componentes que ficam rodando**, para quem instala um sozinho em outra sessão (Sway puro, niri, Hyprland com o uwsm): `swaydesk-dock`, `-drawer` (a grade de apps), `-notifd`, `-osd`, `-switcher`, `-displays` e `-clipboard`, cada um um `.service`, iniciado com `systemctl --user enable --now swaydesk-dock.service`. Nenhum pacote os ativa, e eles nunca rodam na sessão do Swaydesk. Ao lado de uma cópia já rodando, a dock, a grade, a troca de janelas, as telas e o indicador saem sem barulho; o serviço de notificações espera o outro sair; na área de transferência, use o serviço ou as suas próprias linhas do `wl-paste`, não os dois. Os apps abertos pela dock, pela grade ou por uma notificação continuam abertos quando o serviço para ou reinicia. No Sway puro, é mais simples incluir o trecho do componente (veja abaixo).
- **Trechos opcionais para o Sway puro.** Cada um desses componentes, e o bloqueio, traz um `/usr/share/swaydesk/sway/config.d/50-<pacote>.conf`: acrescente `include /usr/share/swaydesk/sway/config.d/50-swaydesk-dock.conf` (por exemplo) ao config do Sway, e ele inicia o serviço do componente com este Sway, acrescenta as teclas dele e o para quando o Sway sai (o do bloqueio inicia o seu swayidle). Os itens da barra trazem um módulo do Waybar para colar, `/usr/share/swaydesk/waybar/<pacote>.jsonc`. Nada liga sozinho, e na sessão do Swaydesk os trechos não fazem nada.
- **A cafeína fora da sessão do Swaydesk não mexe mais no seu swayidle.** Antes, ela o trocava por um sem tempos, e desligar a cafeína deixava o nosso no lugar até o próximo login. Agora ela segura um inibidor de inatividade (o novo `swaydesk-caffeinate`, no `swaydesk-caffeine`), que o swayidle e os outros gerenciadores de inatividade respeitam. Na sessão do Swaydesk, nada muda.
- **O `swaydesk-lock` sem argumentos bloqueia a tela**, e assim funciona sozinho: num atalho e como o `timeout` e o `before-sleep` do swayidle. Ele volta assim que a tela fica bloqueada, ou na hora se ela já estava, como o `swaylock -f`, e não segura a suspensão. O `swaydesk-lock --help` mostra o uso.
- **Tamanho do cursor.** O Tema do Desktop tem uma lista **Tamanho do cursor**, abaixo dos ícones, só com os tamanhos que o tema do cursor tem; a escolha vale na hora. No terminal: `swaydesk-theme cursor` lista os tamanhos, e `swaydesk-theme cursor N` (de 16 a 96) escolhe um; no `config.toml`, é o `cursor_size`. Os apps GTK 4 acompanham na hora, e os Qt 6 no Wayland também, embora alguns mostrem a seta simples até serem reabertos; os GTK 3, Qt 5, Electron e X11, quando reabertos. O cursor do próprio Sway acompanha com qualquer tema de cursor, e uma linha de seat sua no `50-local.conf` continua valendo depois de recarregar.

### Mudanças

- **Todo campo de busca segue o do lançador**: a área de transferência, a grade de apps, o app Tema do Desktop e a Ajuda. A mesma altura, cantos arredondados, a lupa na cor de destaque e um só texto, "Buscar…". Em todos eles, o primeiro Esc limpa o texto e o segundo fecha. Até agora, o Esc fechava o histórico da área de transferência na hora.
- **Arch: no console (TTY), o layout Inglês (EUA, internacional, com teclas mortas) agora tem o ç no AltGr+,**, como na sessão, e uma senha com ç também funciona ali. Uma instalação nova já vem assim. Numa existente, rode uma vez `sudo localectl set-x11-keymap us "" intl` (o pacote traz o mapa do console; o comando só passa a usá-lo).
- **Um componente que não acha um dos seus scripts auxiliares agora avisa**, uma vez, na saída de erro: qual script, onde procurou e qual pacote instalar.
- **O Tema do Desktop sem papel de parede:** sem o arquivo do papel de parede (numa instalação avulsa, por exemplo), o **Usar a cor do papel de parede** começa desligado, em vez de avisar a cada login. Quando houver um papel de parede, ele liga sozinho, a menos que você o tenha escolhido. Sem nenhum tema GTK instalado, a lista agora diz isso e sugere o gnome-themes-extra, em vez de "Nenhum tema encontrado".
- **Uma captura ou gravação sem um programa diz qual falta** ("Falta instalar: wf-recorder."), em vez de "Não foi possível descobrir a tela em foco."
- **O `--help`** do `swaydesk-session-menu` e do `swaydesk-lock` mostra o uso e sai, em vez de abrir o menu ou bloquear.
- **O serviço de notificações, com outro já rodando** (o mako, por exemplo), agora diz na saída de erro qual programa tem o nome. Ele continua esperando e assume quando o outro sai.

### Correções

- **A cor de destaque automática** (Tema do Desktop, **Usar a cor do papel de parede**) não achava o papel de parede quando o `XDG_DATA_HOME` apontava para outro lugar que não o `~/.local/share`. Agora ela lê o mesmo arquivo que o papel de parede e a tela de bloqueio usam.
- **O ícone do monitor do sistema na barra** agora se atualiza quando o popup abre e fecha. Antes, o popup apagava o arquivo de sinal do ícone em vez de sinalizá-lo.
- **Iniciado pelo nome do pacote** (`exec swaydesk-osd-bar` no Sway puro), o indicador de volume e brilho nunca aparecia: o volume mudava, mas a barra não. Ele, e todo popup da barra, agora roda com o nome que as teclas e os ícones procuram.

## 0.1.6.1 — 2026-11-24

Só imagens de instalação: as imagens do Debian 13 e do Arch da 0.1.6. Os pacotes continuam na 0.1.6.

### Imagens de instalação

- **O instalador exige uma senha de pelo menos 4 caracteres para o primeiro usuário.**
- Elas também trazem as mudanças de imagem listadas na 0.1.6: nada de `/etc/calamares` no sistema instalado, no Debian 13 e no Arch; no Arch, formatos em português com um fuso no Brasil, a página de teclado começando no layout US e um menu do GRUB sem todas as entradas de boot do firmware.

## 0.1.6 — 2026-11-24

Uma animação de arraste na dock, um app Tema do Desktop que mantém as suas escolhas e um tema aplicado de fora da sessão que chega à sessão aberta. As imagens de instalação vêm com a 0.1.6.1.

### Novo

- **A dock anima o arraste**: o ícone arrastado levanta e segue o ponteiro, os outros abrem espaço deslizando, e ao soltar ele assenta no lugar. Desliga com `gtk-enable-animations=false`.

### Mudanças

- **Debian 13: um `apt install swaydesk-desktop` simples não puxa mais um segundo agente do polkit (ukui-polkit)**, que trazia umas 50 bibliotecas (OpenCV e GDAL entre elas) e nunca rodava no Sway. O agente do polkit agora vem primeiro nas dependências do pacote, e o apt escolhe o mate-polkit.

### Correções

- **O Tema do Desktop mantém o que você escolheu**:
  - Uma cor de destaque própria, definida com `swaydesk-theme set … --accent #hex` ou a do próprio tema, aparece como uma amostra "Personalizada", selecionada, e aplicar outro estilo a mantém. Antes, ela abria como a amostra mais próxima, com Aplicar já aceso.
  - Abrir o app e fechar sem mexer em nada não muda mais a variante aplicada.
  - O aviso sobre um `gtk.css` que não é do Swaydesk, ou sobre outro desktop instalado, agora aparece ao abrir o app, e não só depois de Aplicar.
  - Com a integração de desktop do snapd instalada, escolher o adw-gtk3 mostra um aviso: os apps snap não o trazem, e o snapd vai pedir a cada login para instalar um snap de tema.
- **O `swaydesk-theme set` rodado fora da sessão** (por ssh, pelo cron ou num TTY) agora grava as configurações que a sessão aberta lê. Os apps GTK 4 e o portal do desktop acompanham na hora. A barra e o próprio Sway pegam a mudança no próximo login, como o comando avisa.
- **A tela de bloqueio** não registra mais linhas `Gdk-CRITICAL` a cada bloqueio.

### Imagens de instalação

A 0.1.6 não traz imagens novas. Estas mudanças chegam a elas na 0.1.6.1:

- **Debian 13 e Arch:** os arquivos do instalador não ficam mais em `/etc/calamares` no sistema instalado.
- **Arch:**
  - Com um fuso no Brasil, os números e as datas do sistema instalado ficam em português, como no Debian.
  - A página de teclado do instalador começa no layout US.
  - O menu do GRUB instalado não lista mais todas as entradas de boot do firmware: as entradas de BootNext do GRUB 2.16 ficam desligadas.

### Atualizando da 0.1.5

- **No Debian 13, instalado pelos pacotes ou por uma imagem do Swaydesk anterior à 0.1.5**, pode haver um segundo agente do polkit (ukui-polkit) e umas 50 bibliotecas que vieram com ele. `dpkg -l ukui-polkit` mostra se ele está instalado. Eles não são usados no Swaydesk. Para remover o agente e o arquivo de autoinício dele, rode `sudo apt purge ukui-polkit`. Depois, o `sudo apt autoremove` remove os pacotes de que nada mais precisa, no sistema todo, e não só esses: leia a lista antes de confirmar.
- O `swaydesk-theme set` de fora da sessão chega a uma sessão aberta depois da atualização; entre de novo uma vez.

## 0.1.5 — 2026-11-23

ç e acentos no Chromium e nos apps Electron pelo fcitx5, ligado por padrão nas imagens de instalação, e uma tela de bloqueio que não usa mais o swaylock, e por isso uma senha com acento a destrava.

### Novo

- **ç e acentos no Chromium e nos apps Electron (fcitx5)**: no Wayland, o Chromium, o Chrome, o Vivaldi, o Brave e os apps Electron (VS Code, Slack, Discord) ignoram o `~/.XCompose` e compõem com uma tabela própria, e `'` + `c` dava `ć`. Com `input_method = true` no `[enabled]` do `~/.config/swaydesk/config.toml` e o pacote `fcitx5` instalado, a sessão sobe o fcitx5. Os navegadores abertos com `--enable-wayland-ime --wayland-text-input-version=3` passam a dar `ç`.
  - A opção vem **desligada nos pacotes e ligada nas imagens de instalação do Debian 13 e do Arch**. As imagens trazem o `/etc/swaydesk/config.toml`, uma nova camada do sistema para os padrões do `[enabled]`. Uma chave no seu próprio `config.toml` sempre vence.
  - O fcitx5 não atrapalha. Os atalhos dele ficam desligados (o Super+Espaço continua trocando o layout no Sway), assim como o ícone na bandeja e os avisos. Ele usa o layout de teclado da sessão, e os apps GTK continuam compondo sozinhos.
  - No Arch, os arquivos de opções que os lançadores dos navegadores leem (`chromium-flags.conf`, `code-flags.conf`…) são criados em `~/.config`, só para o que está instalado e só se não existirem. Um navegador instalado no meio da sessão ganha o arquivo no próximo login.
  - Nada acontece se outro método de entrada (o IBus, por exemplo) estiver configurado ou rodando. Para desligar, `input_method = false`, a partir do próximo login. No Arch isso não basta: as limitações conhecidas da 0.2.6 têm o comando que também é preciso.

### Mudou

- **A tela de bloqueio não usa mais o swaylock**, que não tem teclas mortas: uma senha com acento digitado como `´` e depois a letra nunca o destravava.
  - O bloqueio tenta primeiro o próprio Swaydesk; no Debian 13, é a versão em GTK 3, que agora faz parte do `swaydesk-session`. O último recurso agora é o **gtklock**, dependência em todas as distribuições.
  - Se um bloqueio parar sem desbloquear, outro assume, e a área de trabalho nunca aparece no meio.
  - Se nenhum bloqueio conseguir subir, uma notificação crítica avisa que a tela não está bloqueada.
- **A tela de bloqueio tem regras de login próprias**, o `/etc/pam.d/swaydesk-lock` (iguais às do login do sistema), e não depende mais do arquivo do swaylock.
- **O campo de senha nunca passa por um método de entrada**, mesmo com o fcitx5 ou o IBus rodando, e as teclas vão direto para o campo.
- **Senha errada**: a tela de bloqueio agora mostra tudo o que o sistema diz. No Arch, depois de três senhas erradas, isso quer dizer "The account is locked due to 3 failed logins. (10 minutes left to unlock)", e a mensagem fica na tela. A espera curta depois de três erros agora tem contagem ("Muitas tentativas: tente de novo em N s").

### Corrigido

- **Arrastar um ícone fixado na dock** agora acompanha o ponteiro: o ícone corria na frente dele, e um arraste lento ou um ícone solto além de uma das pontas da dock parava antes de onde você o soltou.

### Imagens de instalação

- As imagens do Debian 13 e do Arch trazem o `fcitx5` e ligam o método de entrada pelo `/etc/swaydesk/config.toml`, na sessão live e no sistema instalado (veja **Novo**).

### Atualizando da 0.1.4

- Depois da atualização, nenhum pacote do Swaydesk precisa mais do swaylock. Ele continua instalado: o sway só o sugere, e por isso o `apt autoremove` e o `pacman -Qdt` não mexem nele. Se nada mais seu o usar, remova com `sudo apt remove swaylock` no Debian e no Ubuntu, ou `sudo pacman -Rns swaylock` no Arch.

## 0.1.4 — 2026-11-23

A cor de destaque chega aos apps GTK, os apps da pasta de início automático abrem com a sessão, os computadores sem bateria ganham os perfis de energia, e os sistemas instalados pelas imagens 0.1.3.x voltam a dar boot com o Secure Boot depois de perder a entrada de boot.

### Novo

- **Cor de destaque nos apps GTK**: a cor de destaque, escolhida por você ou tirada do papel de parede, agora também colore os apps GTK 3 e GTK 4, pelos arquivos `~/.config/gtk-3.0/gtk.css` e `~/.config/gtk-4.0/gtk.css`. Todo desktop lê esses arquivos, então o Swaydesk só os grava quando nenhuma outra sessão de desktop (GNOME, KDE Plasma…) está instalada. Um `gtk.css` que você editou não é tocado. Nos dois casos, o `swaydesk-theme set` mostra um aviso, e o Tema do Desktop também, quando você aplica um tema, na mensagem do topo da janela.
- **adw-gtk3**: o `swaydesk-desktop` agora traz o pacote `adw-gtk-theme` (o tema [adw-gtk3](https://github.com/lassekongo83/adw-gtk3), que segue a cor de destaque), e as contas novas usam o `adw-gtk3-dark` quando o tema Mint-Y não está instalado. A família adw-gtk3 aparece no Tema do Desktop. No Arch, ele vem do repositório `extra`. No Ubuntu com o snapd-desktop-integration (o Ubuntu Desktop), as contas novas usam o `Adwaita-dark`, como na 0.1.3.1, e não o `adw-gtk3-dark`: os snaps não têm o adw-gtk3, e o snapd pedia a cada login para instalar um snap de terceiros do tema ("Some required themes are missing") e abria um pedido de senha ao abrir um app snap. O adw-gtk3 continua instalado e pode ser escolhido no Tema do Desktop; escolhê-lo traz o pedido do snapd de volta. Para voltar ao Adwaita depois de experimentar o adw-gtk3, escolha o Adwaita (Escuro) no Tema do Desktop.
- **Perfis de energia em desktops**: num computador sem bateria, o popup Sistema ganha a linha **Perfil de energia**, com os perfis que o power-profiles-daemon oferece. O popup da bateria, que tem os mesmos botões, não aparece sem bateria. Ponha `power_profiles_in_system = "always"` no `config.toml` para ter a linha também nos notebooks, ou `"never"` para escondê-la; o padrão, `"auto"`, só a mostra sem bateria.
- **Animações de janela no SwayFX 0.6**: `animation_duration_ms` em `[effects]` (de 0 a 5000, padrão 0, desligado) define a duração das animações de abrir e fechar do SwayFX. Precisa do SwayFX 0.6: no 0.5, qualquer valor acima de 0 é um erro de configuração que a barra de erro do Sway mostra, e o resto da configuração carrega normalmente.
- **Pacotes de idioma no Ubuntu**: no Ubuntu e no Linux Mint instalados pelos pacotes, um aviso único mostra o comando que instala as traduções do GTK para o seu idioma (`sudo apt install language-pack-gnome-<idioma>`), para o seletor de arquivos e os diálogos do GTK não ficarem em inglês. Ele não aparece em inglês nem quando o pacote já está instalado.
- **Apps da pasta de início automático**: os apps de `~/.config/autostart` e `/etc/xdg/autostart` (Nextcloud, Dropbox, um `.desktop` que você pôs ali) agora abrem na sessão do Swaydesk, pelo systemd, e fecham no logout. As entradas do que o Swaydesk já roda, ou que brigam com ele, são puladas só na sessão do Swaydesk: blueman, nm-applet, os agentes do polkit, xapp-sn-watcher, o update-notifier do Ubuntu, o touchegg do Mint (os gestos de 3 e 4 dedos já são do Sway), o `im-launch` do im-config e o pulseaudio quando o servidor de som é o PipeWire. O GNOME, o KDE ou o Cinnamon da mesma conta continuam abrindo-as. Para usar o IBus ou o fcitx5 no Swaydesk, suba-o pelo `~/.config/sway/config.d/50-local.conf` (`exec ibus-daemon -drx` ou `exec fcitx5 -d`); a entrada de autostart do próprio fcitx5 continua valendo. Para desligar, ponha `autostart = false` em `[enabled]` do `~/.config/swaydesk/config.toml` (num arquivo de uma versão anterior a chave não existe, o que vale ligado: acrescente a linha). Para pular um app só, vale a regra de sempre: uma cópia em `~/.config/autostart` com `Hidden=true`. No Linux Mint, isso faz o gerenciador de atualizações do próprio Mint (mintupdate) abrir também na sessão do Swaydesk, e o `update_notifier = false` não o desliga: desmarque-o em Aplicativos de Sessão do Cinnamon (isso o desliga no Cinnamon também; para escondê-lo só no Swaydesk, ponha uma cópia da entrada dele em `~/.config/autostart` com `NotShowIn=sway;`).
- **Arch: a janela de atualização roda o `paku maintain`**: as notícias do Arch, depois a atualização completa (repositórios oficiais, AUR e Flatpak) e então a limpeza: pacotes órfãos, Flatpaks sem uso, o cache de pacotes, arquivos `.pacnew`, a checagem de kernel novo e os serviços a reiniciar. Todo passo que apaga ou muda algo tem Não como padrão. A tela de login e a sua sessão nunca são reiniciadas; quando é preciso reiniciar, uma linha avisa. A atualização do firmware continua sendo um passo à parte, depois dele.
- **As mensagens da tela de login vão para o journal do sistema**: `sudo journalctl -t swaydesk-greeter` (ou sem sudo, no grupo `adm` ou `systemd-journal`), em todas as distribuições. Antes, nada do que ela registrava ficava guardado, e uma sessão que não abria não deixava rastro. Senhas nunca são registradas, e um nome digitado em **Outro usuário…** aparece como `<user>` nos erros registrados.

### Mudou

- **As bordas das janelas têm 3 px em vez de 2**, nas janelas lado a lado e nas flutuantes. Uma janela sozinha na área de trabalho continua sem borda, e a ativa continua se destacando pela cor. Um `default_border` seu no `~/.config/sway/config.d/50-local.conf` continua valendo.
- **Os campos de busca e de senha ficaram iguais**: o campo de senha da tela de bloqueio deixa de ser uma pílula e ganha o estilo das buscas da grade de apps e do histórico da área de transferência (cantos de 8 px, uma borda fina, a cor de destaque no foco), e o campo de busca do lançador (rofi) ganha a mesma borda, sempre na cor de destaque, já que ele está sempre com o foco. Na grade de apps e no histórico, a lupa agora fica à mesma distância do texto que no lançador.
- O `~/.config/sway/config.d/50-local.conf` de uma conta nova agora vem com os comentários no idioma da sessão (inglês, português ou espanhol); antes vinha sempre em português. Um arquivo que já existe nunca é tocado.
- No Debian e no Ubuntu, o `swaydesk-desktop` também traz o pacote novo `swaydesk-efi`, que mantém o caminho de boot reserva do firmware funcionando com o Secure Boot nos sistemas instalados por uma imagem do Swaydesk (veja **Corrigido** e **Atualizando da 0.1.3.x**). Em qualquer outro sistema, inclusive num que só adicionou o repositório do Swaydesk, ele não faz nada: nunca mexe na partição EFI, nas entradas de boot nem nos arquivos de outro sistema. Para desligá-lo: `sudo mkdir -p /etc/swaydesk && echo off | sudo tee /etc/swaydesk/efi-fallback`. Para ver por que ele agiu ou não num sistema, rode `sudo SWAYDESK_EFI_VERBOSE=1 /usr/libexec/swaydesk/swaydesk-efi-fallback`.
- No Debian e no Ubuntu, o pacote novo `swaydesk-dpkg-includes` mantém as traduções do Swaydesk nos sistemas cujo dpkg as descarta (veja **Corrigido**). Ele só acrescenta um filtro do dpkg para os arquivos de tradução do próprio Swaydesk.
- **Arch: o `swaydesk-desktop` depende do paku** (0.3.0 ou mais novo), o wrapper do pacman e do AUR que o Swaydesk usa nas atualizações, vindo do repositório do Swaydesk, e do `archlinux-contrib` (para a checagem dos serviços). O paku usa o paru, o yay ou o pikaur se um deles estiver instalado (ou o indicado em `~/.config/paku/config`), e só o pacman se não houver nenhum. O Swaydesk continua sem instalar nenhum helper do AUR.
- **As pastas de configuração agora se chamam `swaydesk`**: `~/.config/swaydesk`, `~/.local/share/swaydesk` e `~/.local/state/swaydesk` (eram `sway-desktop`), e a pasta da Waybar `~/.config/swaydesk-desktop/waybar` vai para `~/.config/swaydesk/waybar`. Elas mudam no primeiro login depois da atualização, nunca no meio de uma sessão, e os nomes antigos ficam como links: os caminhos antigos continuam funcionando por eles, sem nada a fazer. O cache recomeça em `~/.cache/swaydesk`. Veja **Atualizando da 0.1.3.x**.
- Os READMEs e o site agora dizem com todas as letras: o Swaydesk é um projeto independente feito sobre o [Sway](https://swaywm.org), sem ligação com o projeto Sway nem com o endosso dele ou dos seus desenvolvedores.

### Corrigido

- **A dock no SwayFX 0.6** nunca aparecia: o SwayFX para de redesenhar um painel que está quase todo fora da tela, e a dock começava a subir dali. Agora ela mantém uma pequena parte na tela enquanto desliza, e nada fica na tela depois que ela se esconde.
- **A grade de apps sumia depois do login, ou o Super não fazia nada**, quando outro usuário do mesmo computador estava com a grade ou a tela de bloqueio abertas: os scripts do Swaydesk confundiam os processos dele com os seus. Agora toda busca de processo só enxerga os seus. A grade também reinicia sozinha se parar, como a dock já fazia.
- **O Bluetooth pedia a senha de administrador a cada login** no Debian e no Ubuntu, numa conta fora dos grupos `sudo` e `netdev`: o plugin KillSwitch do blueman agora fica desligado na sessão do Swaydesk. Ligar o Bluetooth pelo popup agora também tira um bloqueio por software (a tecla de modo avião, `rfkill block`) sem pedir senha.
- **O Tema do Desktop perdia mudanças feitas de fora**: com qualquer coisa pendente na janela, uma mudança feita fora dela (`swaydesk-theme set` num terminal, a troca automática entre claro e escuro) era ignorada, e o **Aplicar** a desfazia. Agora os campos que você não mexeu na janela seguem a mudança, e só os editados ficam.
- **O Swaydesk em inglês no Ubuntu minimizado** (as imagens de servidor e de nuvem), cujo dpkg descarta as traduções de todos os pacotes: agora o Swaydesk mantém as suas. As traduções dos outros pacotes, as dos pacotes de idioma inclusive, voltam com o `sudo unminimize`, e num sistema assim o aviso do pacote de idioma mostra o `sudo unminimize` primeiro.
- **Sem boot com o Secure Boot depois de perder a entrada de boot**, nos sistemas Debian 13, Debian testing e Ubuntu instalados pelas imagens 0.1.3.x: o caminho reserva do firmware (`EFI/BOOT/BOOTX64.EFI`) tinha o GRUB, que o Secure Boot recusa, então um reset do firmware ou o disco levado para outro PC deixava o sistema sem boot. Agora o caminho reserva tem o shim assinado, com tudo o que precisa para dar boot e recriar a entrada. Os sistemas Debian 13 e Debian testing recebem a correção na atualização; os Ubuntu, na próxima atualização do GRUB ou do shim (veja **Atualizando da 0.1.3.x**).
- **O nome do layout do teclado** no canto da tela de login e na tela de bloqueio agora vem no idioma do sistema ("Português (Brasil)", "Portugués (Brasil)" em vez de "Portuguese (Brazil)"), pelas traduções do próprio xkeyboard-config. No Ubuntu e no Mint elas vêm com o pacote de idioma (`language-pack-pt-base`, `language-pack-es-base`); sem ele, o nome fica em inglês.
- **A data da tela de login e da tela de bloqueio** segue o mesmo idioma do relógio da sessão: a chave `locale` do `~/.config/swaydesk/config.toml` (na tela de bloqueio) ou do `/etc/swaydesk-greeter/config.toml` (na tela de login), se definida; senão `LC_ALL`, `LC_TIME` e por fim `LANG` (na tela de login, lidos do `/etc/locale.conf` ou do `/etc/default/locale`). A tela de login só lia o `LANG`. Um `LC_TIME=C.UTF-8` posto de propósito continua dando datas no formato ISO. Se o idioma escolhido não estiver gerado no sistema, a data agora usa o idioma dos textos da tela, e não o formato C. No Arch, depois de editar o `/etc/locale.conf` à mão, rode `sudo locale-gen`.
- Arch: o idioma do sistema, do `/etc/locale.conf`, agora é habilitado no `/etc/locale.gen` e gerado quando o `swaydesk-desktop` é instalado ou atualizado. Antes, um idioma não gerado deixava a sessão em inglês.

### Imagens de instalação

- **Imagens só do Debian 13 e do Arch a partir da 0.1.4**: o Ubuntu 26.04 e o Debian testing se instalam pelos pacotes, do repositório do Swaydesk num sistema que você mesmo instala (o Debian testing é de melhor esforço). Os sistemas instalados pelas imagens do Ubuntu e do Debian testing da 0.1.3.x continuam recebendo as atualizações do Swaydesk pelo repositório, inclusive a correção do Secure Boot (veja **Atualizando da 0.1.3.x**).
- **"Swaydesk" no menu de boot**: na imagem do Debian 13, a entrada de boot do firmware e o menu do GRUB se chamam Swaydesk, e os arquivos de boot ficam em `EFI/swaydesk`, em todas as atualizações do GRUB. Ao lado de um Debian ou Ubuntu comum no mesmo disco, cada sistema fica com a sua pasta.
- **Reserva do Secure Boot**: também na imagem do Debian 13, o caminho reserva do firmware tem o shim assinado, então o sistema instalado dá boot com o Secure Boot mesmo depois de perder a entrada de boot, e a entrada volta sozinha. Antes, o caminho reserva tinha o GRUB, que o Secure Boot recusa.
- A imagem do Debian 13 ficou cerca de 8% menor (compressão xz, como a do Debian testing da 0.1.3.x usava); a sessão live leva cerca de 4 segundos a mais para abrir (42 s em vez de 38 s num pendrive).

### Atualizando da 0.1.3.x

- **Debian 13 e Debian testing instalados por uma imagem do Swaydesk**: a correção do Secure Boot chega com o `apt upgrade`, e não há nada a fazer.
- **Ubuntu instalado por uma imagem do Swaydesk**: a correção do Secure Boot chega com a próxima atualização do GRUB ou do shim; para tê-la já, rode `sudo apt install --reinstall grub-efi-amd64-signed shim-signed`. O boot do dia a dia não muda em nenhum caso: só um sistema que perde a entrada de boot precisa da correção. Essa atualização do GRUB passa a entrada de boot para `EFI/swaydesk`, ainda uma só entrada "Swaydesk", e a pasta antiga `EFI/ubuntu` fica sem uso. Dá para apagá-la à mão, mas só se nenhum outro Ubuntu ou Linux Mint estiver instalado no mesmo disco, porque eles usam essa mesma pasta; o `sudo efibootmgr -v` mostra quais entradas apontam para ela.
- **Arch, se você instalou o pacu**: ele agora se chama paku, e o pacu saiu do repositório do Swaydesk. Rode `sudo pacman -Syu paku` e responda `y` para remover o pacu. O `swaydesk-desktop` traz o paku de qualquer jeito.
- **Tema GTK**: as contas que já existem continuam com o tema que tinham, como o `Adwaita-dark`. Para ter a cor de destaque nos apps GTK 3, escolha o **adw-gtk3** no Tema do Desktop.
- **Pastas de configuração**: a sessão aberta durante a atualização continua usando as pastas antigas; elas mudam no próximo login. Se uma pasta antiga e a nova já existirem com um item de mesmo nome, nada é movido: a pasta antiga continua em uso e o log da sessão avisa (`grep kept: ~/.local/state/sway/sway.log`); junte-as à mão para trocar. Voltar para a 0.1.3.x não exige nada, porque ela lê os nomes antigos pelos links. O `~/.cache/sway-desktop` antigo pode ser apagado.
- **Ubuntu instalado pelos pacotes**: para ter os textos do próprio GTK (o seletor de arquivos, os diálogos) no seu idioma, rode o comando do aviso do login, `sudo apt install language-pack-gnome-<idioma>`, como `language-pack-gnome-pt`. Num Ubuntu minimizado, rode antes o `sudo unminimize`.

### Limitações conhecidas

- Com o adw-gtk3 no Debian 13 (GTK 4.18), os apps GTK 4 que não usam a libadwaita (como o `gtk4-widget-factory`) aparecem no estilo claro do adw-gtk3 mesmo com um tema escuro. Os apps de libadwaita (a maioria dos apps do GNOME, como o Editor de Texto) e os apps GTK 3 ficam escuros. No Ubuntu 26.04 e no Arch, todos seguem o estilo escuro.
- Com outro desktop instalado ao lado do Swaydesk, a cor de destaque não chega aos apps GTK, porque os arquivos que ela precisa coloririam esse desktop também.
- No Debian 13, o primeiro login de uma conta nova ainda pede a senha do chaveiro uma vez; isso vem de um bug do gnome-keyring 48, corrigido no Debian 14.
- Com um GNOME ou KDE aberto em outro VT ao mesmo tempo que o Swaydesk, os dois dividem o mesmo ambiente do systemd do usuário: enquanto o Swaydesk estiver aberto, o autostart desse desktop também pula o blueman e o nm-applet, e um app que ele abrir depois do seu login no Swaydesk fecha quando você sai do Swaydesk.
