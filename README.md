# English Tutorial OpenMic 🇺🇸

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Tests](../../actions/workflows/tests.yml/badge.svg)](../../actions/workflows/tests.yml)

Turn your Android phone into a wireless microphone for Linux, Windows and Mac over your WiFi network, and hear the computer on the phone or its headphones. An actively maintained alternative to WoMic and AudioRelay. Free, with no time limit and no ads.

<p align="center">
  <img src="docs/images/desktop.png" alt="The desktop app, on air and showing which program is using the microphone" height="420">
  &nbsp;
  <img src="docs/images/phone.png" alt="The phone app, on air and playing the computer's sound" height="420">
</p>

- 🎙️ **The phone as a microphone** in Discord, games, OBS or any other program, with the background noise removed and the voice treated as in a studio.
- 🎧 **The computer's sound on the phone**, on its speaker or headphones, at the same time as the microphone.
- 🔇 **Mute with a key** or a mouse button of your choice, even in the middle of a game.
- 🔄 **Connects and updates by itself**: open the app and talk.

| | Needs |
|---|---|
| **Phone** | Android 7 or newer |
| **Linux** | PipeWire or PulseAudio |
| **Windows** | Windows 10 or 11, and the free VB-CABLE. To hear the computer on the phone, Windows 10 from May 2020 on |
| **Mac** | macOS 11 or newer, and the free BlackHole. To hear the computer on the phone, macOS 14.2 or newer |

The two apps find each other automatically on the same WiFi network (no need to type an IP address), though you can still enter one manually if automatic discovery doesn't work on your network.

Both apps follow your system language — Portuguese or English.

## Installing on Windows

1. Open PowerShell and run:

   ```powershell
   irm https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.ps1 | iex
   ```
2. Install [VB-CABLE](https://vb-audio.com/Cable/) once and restart. Windows only lets a signed driver create a microphone, and this free one does it; OpenMic shows a button for it if it is missing.
3. Open OpenMic from the Start menu. If the firewall asks, allow private networks.
4. In your call app, choose **CABLE Output** as the microphone.

## Installing on a Mac

With [Homebrew](https://brew.sh):

```bash
brew install blackhole-2ch
curl -fsSL https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.sh | bash
```

Restart the Mac once, so it notices the new audio device. Then open OpenMic from the Applications folder in your home, allow it to use the local network, and choose **BlackHole 2ch** as the microphone in your call app.

## Installing on Linux

### Installer (recommended)

```bash
curl -fsSL https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.sh | bash
```

Works on any distro with PipeWire or PulseAudio. It installs for your user only (no `sudo`), and if a system package is missing it tells you the exact command to run. Then open OpenMic from the app menu, or:

```bash
openmic            # start it
openmic mute       # mute or unmute the microphone
openmic update     # get the latest version: a download of about 20 MB
openmic uninstall  # remove it
```

There is no need to update by hand: on every system, OpenMic gets new versions ready by itself, and a button offers to restart when one is. Otherwise it takes over the next time you open the app. "Check for updates", under "Settings and details", looks right away.

**Audio backend:** OpenMic creates the virtual microphone through PipeWire's PulseAudio compatibility layer (`pactl`). This ships by default on current Ubuntu, Fedora, and Arch — if your distro still uses plain PulseAudio (no PipeWire), the app needs `pactl` on your `PATH`, which PulseAudio also provides, so it should still work.

### Running in the background

The desktop app registers itself in your system's app launcher the first time it runs (no manual setup). Closing its window minimizes it to the system tray instead of quitting — the server and any connected phone keep running. Right-click the tray icon and choose "Quit" to actually quit. Turn on "Start with the system" under "Settings and details" to have it launch on login; if the microphone was on when you last used it, it comes back on by itself.

If your desktop environment has no system tray (some minimal Wayland setups), closing the window quits the app normally instead.

## Installing on Android

1. Open OpenMic on the computer and click **Get the phone app**.
2. Point the phone's camera at the code and open the link. The app downloads.
3. Open the downloaded file. If the phone asks, allow installing apps from this source.
4. If Play Protect says it doesn't know the app, open the details and choose to install anyway. There is no need to turn it off.
5. Open OpenMic on the phone, pick your computer and confirm the PIN.

After installing, you can take that permission back from the browser: OpenMic keeps working. Reading this on the phone? [Download it directly](../../releases/download/android-latest/OpenMic.apk).

**Updates** come from inside the app: below the microphone it says whether you have the latest version, and "Check for updates" looks right away. When there is a new one, the button becomes "Update OpenMic"; tap it and the app downloads and installs it over itself. For that, Android needs you to allow OpenMic to install apps; the app explains it the first time you open it, before Android asks. It is used only for its own updates ([the code](mobile/android/app/src/main/kotlin/dev/openmic/openmic_mobile/UpdateReceiver.kt)), and only after you tap the button. The app closes when it finishes: open it again, everything is as you left it. Checking for and downloading updates is the only time the app contacts the internet.

While streaming, the Android app shows a persistent "OpenMic ativo" notification. This isn't optional — it runs a foreground service so Android doesn't suspend microphone capture when you lock your screen or switch apps. It goes away when you disconnect.

There is no iPhone version.

## While you're connected

- **Mute**: with the button on the phone or on the computer, whichever is closer; both show it.
- **Mute key**: under "Settings and details", click "Mute key" and press what you want: a key, a combination, Ctrl, Shift or Alt alone, the middle click or a side button of the mouse. It mutes and unmutes whatever window is open, with a short sound so you know without looking. "Clear" leaves none. On Hyprland, X11 and Windows the key still reaches your game; macOS, KDE and GNOME keep it for OpenMic, and the last two ask you first and only offer keys. Other Wayland desktops, such as Sway, let no program hear keys: make a shortcut there that runs `openmic mute`.
- **Connects by itself**: opening the app on the phone connects it to the last computer, listening to it if you were. Turn off "Connect by itself" on the phone if you'd rather choose.
- **Listen to the computer on the phone**: turn on "Listen to the computer" on the phone and everything the computer plays comes out there instead, or on the headphones connected to it, together with the microphone or with it muted, and with the screen off too. If the phone goes away, the sound comes back to the computer by itself. To hear it on both, turn on "Play on this computer too" on the computer. Use headphones, or people on a call hear an echo. There is a short delay, and Bluetooth headphones add their own. The first time, a Mac asks for permission to record its sound; it may ask again after an update.
- **Studio voice**: on the computer, what a studio does after the microphone. It takes out the rumble, brings the tone of the phone towards that of a voice recorded well, measuring yours as you talk, tames the "s", and holds the loudness whether you whisper or shout. Turn it off for music, or to hear the difference with "Test microphone".
- **Volume**: the phone goes up to 200% and the computer up to 500%, for quiet microphones. Loud sounds are rounded off instead of crackling.
- **Hear yourself**: click "Test microphone" on the computer to hear exactly what others would. Use headphones, or the phone picks up its own sound and echoes.
- **Audio quality**: the phone offers 16, 24 and 48 kbps (default), which is still very little for WiFi. Lower survives a congested network. Your choice is remembered.
- **Who is listening**: the desktop app says which program is using the microphone, and warns when your call app is on a different one.
- **Connection quality**: the desktop app shows the audio level, bandwidth and packet loss live — that's how you tell "the WiFi is bad" apart from "the microphone is bad".
- **Background noise**: the computer removes it with [RNNoise](https://github.com/xiph/rnnoise), a small neural network trained to keep only the voice, so typing and fans go too. The quieter the room, the less it touches your voice. Everything runs on your computer. For music, or with the phone far away, turn off "Strong noise reduction" under "Settings and details". On Macs with Intel processors or older versions of macOS, where RNNoise isn't available, a simpler reduction is used.
- **Dropouts**: every bit of voice is sent twice, so a short WiFi loss usually isn't heard at all. Audio frames are played in sequence order, and a lost frame is reconstructed by the codec instead of clicking. The buffer adapts to your WiFi: around 20 ms on a good network, more on a bad one, and it shrinks back after a stall instead of leaving the microphone delayed.
- **No time limit**: if the WiFi drops or the computer restarts, the phone reconnects by itself, for up to 30 minutes.
- **Only your phone**: the desktop accepts audio exclusively from a device that completed pairing, so nothing else on the WiFi can push sound into your virtual microphone. The computer's sound also goes only to that phone, and nothing leaves your network.

## Artwork

The background images (`desktop-rs/assets/backdrop.png` and `mobile/assets/background.webp`) are Tokyo Ghoul art. They belong to their authors and are not covered by this project's MIT license. To use others, replace those two files.

## Developing

```bash
# Desktop, in Rust (https://rustup.rs)
cd desktop-rs
cargo test
cargo run --release

# Mobile
cd mobile
flutter pub get
flutter test
flutter analyze
```

The protocol between the two apps is documented in [docs/protocol.md](docs/protocol.md). Both test suites, and one with the two apps together on an emulated phone, run on every pull request, the desktop one on Linux, Windows and macOS.

### Made with

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)

### Publishing a change

Merge it to `main`; there is nothing to build or upload. A change under `desktop-rs/` is built, tested and published for every system, and installs get it by themselves; one under `mobile/` is built, signed and published as an APK.

---

# Tutorial Português OpenMic 🇧🇷

Transforme seu celular Android em um microfone sem fio para Linux, Windows e Mac pela sua rede WiFi, e ouça o computador no celular ou no fone ligado nele. Uma alternativa ao WoMic e AudioRelay mantida ativamente. Grátis, sem limite de tempo e sem anúncios.

<p align="center">
  <img src="docs/images/desktop.png" alt="O app do computador, no ar e mostrando qual programa está usando o microfone" height="420">
  &nbsp;
  <img src="docs/images/phone.png" alt="O app do celular, no ar e tocando o som do computador" height="420">
</p>

- 🎙️ **O celular como microfone** no Discord, em jogos, no OBS ou em qualquer programa, sem o barulho de fundo e com a voz tratada como num estúdio.
- 🎧 **O som do computador no celular**, no alto-falante ou no fone dele, ao mesmo tempo que o microfone.
- 🔇 **Mudo por uma tecla** ou um botão do mouse que você escolhe, até no meio do jogo.
- 🔄 **Conecta e se atualiza sozinho**: é abrir o app e falar.

| | Precisa de |
|---|---|
| **Celular** | Android 7 ou mais novo |
| **Linux** | PipeWire ou PulseAudio |
| **Windows** | Windows 10 ou 11, e o VB-CABLE, que é grátis. Para ouvir o computador no celular, Windows 10 de maio de 2020 em diante |
| **Mac** | macOS 11 ou mais novo, e o BlackHole, que é grátis. Para ouvir o computador no celular, macOS 14.2 ou mais novo |

Os dois apps se encontram automaticamente na mesma rede WiFi (sem precisar digitar IP), mas ainda dá pra digitar um manualmente caso a descoberta automática não funcione na sua rede.

Os dois apps seguem o idioma do sistema — português ou inglês.

## Instalando no Windows

1. Abra o PowerShell e rode:

   ```powershell
   irm https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.ps1 | iex
   ```
2. Instale o [VB-CABLE](https://vb-audio.com/Cable/) uma vez e reinicie. O Windows só deixa um driver assinado criar um microfone, e esse, grátis, faz isso; o OpenMic mostra um botão para ele se faltar.
3. Abra o OpenMic pelo menu Iniciar. Se o firewall perguntar, permita em redes privadas.
4. No app da chamada, escolha **CABLE Output** como microfone.

## Instalando no Mac

Com o [Homebrew](https://brew.sh):

```bash
brew install blackhole-2ch
curl -fsSL https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.sh | bash
```

Reinicie o Mac uma vez, para ele reconhecer o novo dispositivo de áudio. Depois abra o OpenMic pela pasta Aplicativos do seu usuário, permita o uso da rede local e escolha **BlackHole 2ch** como microfone no app da chamada.

## Instalando no Linux

### Instalador (recomendado)

```bash
curl -fsSL https://raw.githubusercontent.com/Felipe-Luvizotto/OpenMic/main/install.sh | bash
```

Funciona em qualquer distro com PipeWire ou PulseAudio. Instala só para o seu usuário (sem `sudo`) e, se faltar algum pacote do sistema, mostra o comando exato para instalar. Depois é só abrir o OpenMic pelo menu de aplicativos, ou:

```bash
openmic            # abrir
openmic mute       # mutar ou ativar o microfone
openmic update     # pegar a versão mais nova: um download de uns 20 MB
openmic uninstall  # remover
```

Não precisa atualizar na mão: em qualquer sistema, o OpenMic deixa a versão nova pronta sozinho e mostra um botão para reiniciar. Se você não clicar, ela entra na próxima vez que abrir o app. O "Buscar atualização", em "Ajustes e detalhes", procura na hora.

**Backend de áudio:** o OpenMic cria o microfone virtual através da camada de compatibilidade PulseAudio do PipeWire (`pactl`). Isso já vem por padrão no Ubuntu, Fedora e Arch atuais — se sua distro ainda usa PulseAudio puro (sem PipeWire), o app só precisa do `pactl` disponível no `PATH`, que o PulseAudio também fornece, então deve funcionar do mesmo jeito.

### Rodando em segundo plano

O app desktop se registra sozinho no menu de aplicativos do sistema na primeira vez que roda (sem configuração manual). Fechar a janela minimiza pra bandeja do sistema em vez de sair — o servidor e qualquer celular conectado continuam rodando. Clique com o botão direito no ícone da bandeja e escolha "Sair" pra realmente encerrar. Ligue "Iniciar com o sistema" em "Ajustes e detalhes" pra ele abrir sozinho no login; se o microfone estava ligado na última vez, ele volta ligado.

Se o seu ambiente desktop não tiver bandeja do sistema (alguns setups mínimos de Wayland), fechar a janela encerra o app normalmente.

## Instalando no Android

1. Abra o OpenMic no computador e clique em **Baixar no celular**.
2. Aponte a câmera do celular para o código e abra o link. O app é baixado.
3. Abra o arquivo baixado. Se o celular pedir, permita instalar apps desta fonte.
4. Se o Play Protect avisar que não conhece o app, abra os detalhes e escolha instalar assim mesmo. Não precisa desativar nada.
5. Abra o OpenMic no celular, escolha o seu computador e confirme o PIN.

Depois de instalar, você pode tirar essa permissão do navegador: o OpenMic continua funcionando. Está lendo isto no celular? [Baixe direto](../../releases/download/android-latest/OpenMic.apk).

As **atualizações** vêm de dentro do app: embaixo do microfone ele diz se você está na última versão, e o "Buscar atualização" procura na hora. Quando sai versão nova, o botão vira "Atualizar o OpenMic"; toque nele e o app baixa e instala por cima dele mesmo. Para isso, o Android precisa que você permita que o OpenMic instale apps; o app explica isso na primeira vez que você abre, antes de o Android pedir. Só serve para as atualizações dele mesmo ([o código](mobile/android/app/src/main/kotlin/dev/openmic/openmic_mobile/UpdateReceiver.kt)), e só depois que você toca no botão. O app fecha quando termina: abra de novo, e está tudo como você deixou. Buscar e baixar atualizações é a única vez que o app acessa a internet.

Enquanto transmite, o app Android mostra uma notificação persistente "OpenMic ativo". Isso não é opcional — ela roda um serviço em foreground pra o Android não suspender a captura do microfone quando você trava a tela ou troca de app. Some quando você desconecta.

Não existe versão para iPhone.

## Enquanto estiver conectado

- **Mudo**: pelo botão do celular ou do computador, o que estiver mais perto; os dois mostram.
- **Tecla de mudo**: em "Ajustes e detalhes", clique em "Tecla de mudo" e aperte o que quiser: uma tecla, uma combinação, Ctrl, Shift ou Alt sozinhos, o clique do scroll ou um botão lateral do mouse. Ela muta e ativa com qualquer janela aberta, com um som curto para você saber sem olhar. "Limpar" deixa sem nenhuma. No Hyprland, no X11 e no Windows a tecla continua chegando ao jogo; o macOS, o KDE e o GNOME a reservam para o OpenMic, e os dois últimos perguntam antes e só aceitam teclas. Outros ambientes Wayland, como o Sway, não deixam nenhum programa ouvir teclas: crie lá um atalho que rode `openmic mute`.
- **Conecta sozinho**: abrir o app no celular já conecta no último computador, ouvindo o som dele se você estava. Desligue "Conectar sozinho" no celular se preferir escolher.
- **Ouça o PC no celular**: ligue "Ouvir o som do PC" no celular, e tudo o que toca no computador passa a sair nele, ou no fone ligado a ele, junto com o microfone ou com ele no mudo, e com a tela apagada também. Se o celular sumir, o som volta sozinho para o computador. Para ouvir nos dois, ligue "Tocar também neste PC" no computador. Use fone, senão quem está na chamada ouve eco. Existe um pequeno atraso, e fones Bluetooth somam o deles. Na primeira vez, o Mac pede permissão para gravar o som dele; ele pode pedir de novo depois de uma atualização.
- **Voz de estúdio**: no computador, o que um estúdio faz depois do microfone. Tira o ronco grave, aproxima o tom do celular ao de uma voz bem gravada, medindo a sua enquanto você fala, controla o "s" e segura o volume, sussurrando ou gritando. Desligue para música, ou para ouvir a diferença com o "Testar microfone".
- **Volume**: o celular vai até 200% e o computador até 500%, para microfones baixos. Sons altos são arredondados em vez de estalar.
- **Ouça a si mesmo**: clique em "Testar microfone" no computador para ouvir exatamente o que os outros ouviriam. Use fone, senão o celular capta o próprio som e dá eco.
- **Qualidade do áudio**: o celular oferece 16, 24 e 48 kbps (padrão), que ainda é bem pouco para o WiFi. Menor aguenta rede congestionada. A escolha fica salva.
- **Quem está ouvindo**: o app do computador diz qual programa está usando o microfone e avisa quando o app da chamada está em outro.
- **Qualidade da conexão**: o app do computador mostra o nível do áudio, a banda e a perda de pacotes ao vivo — é assim que você separa "o WiFi está ruim" de "o microfone está ruim".
- **Ruído de fundo**: o computador tira com o [RNNoise](https://github.com/xiph/rnnoise), uma pequena rede neural treinada para deixar só a voz, então teclado e ventilador também somem. Quanto mais silencioso o quarto, menos ele mexe na sua voz. Tudo roda no seu computador. Para música, ou com o celular longe, desligue "Redução forte" em "Ajustes e detalhes". Em Macs com processador Intel ou versões antigas do macOS, onde o RNNoise não está disponível, é usada uma redução mais simples.
- **Cortes no áudio**: cada pedaço de voz é enviado duas vezes, então uma perda curta do WiFi geralmente nem é ouvida. Os quadros são tocados em ordem de sequência, e quadro perdido é reconstruído pelo codec em vez de dar estalo. O buffer se adapta ao seu WiFi: uns 20 ms em rede boa, mais em rede ruim, e volta a encolher depois de uma travada em vez de deixar o microfone atrasado.
- **Sem limite de tempo**: se o WiFi cair ou o computador reiniciar, o celular reconecta sozinho, por até 30 minutos.
- **Só o seu celular**: o computador aceita áudio exclusivamente de um aparelho que concluiu o emparelhamento, então nada mais na rede consegue empurrar som pro seu microfone virtual. O som do computador também vai só para esse celular, e nada sai da sua rede.

## Imagens de fundo

As imagens de fundo (`desktop-rs/assets/backdrop.png` e `mobile/assets/background.webp`) são artes de Tokyo Ghoul. Pertencem aos seus autores e não são cobertas pela licença MIT deste projeto. Para usar outras, troque esses dois arquivos.

## Desenvolvendo

```bash
# Desktop, em Rust (https://rustup.rs)
cd desktop-rs
cargo test
cargo run --release

# Mobile
cd mobile
flutter pub get
flutter test
flutter analyze
```

O protocolo entre os dois apps está documentado em [docs/protocol.md](docs/protocol.md). Os dois conjuntos de testes, e mais um com os dois apps juntos em um celular emulado, rodam em todo pull request, o do desktop em Linux, Windows e macOS.

### Feito com

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)

### Publicando uma mudança

Faça o merge na `main`; não há nada para compilar ou subir. Uma mudança em `desktop-rs/` é compilada, testada e publicada para todos os sistemas, e as instalações pegam sozinhas; uma em `mobile/` é compilada, assinada e publicada como APK.
