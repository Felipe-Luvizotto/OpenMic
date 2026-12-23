# English Tutorial OpenMic 🇺🇸

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Tests](../../actions/workflows/tests.yml/badge.svg)](../../actions/workflows/tests.yml)

Turn your Android or iPhone into a wireless microphone for Linux, Windows and Mac over your WiFi network — an actively maintained alternative to WoMic and AudioRelay. Free, with no time limit.

<p align="center">
  <img src="docs/images/desktop.png" alt="The desktop app, showing which program is using the microphone" height="420">
  &nbsp;
  <img src="docs/images/phone.png" alt="The phone app, on air" height="420">
</p>

- **Desktop app** (Linux, Windows, macOS): provides a virtual microphone and receives the audio stream from your phone.
- **Mobile app** (Android and iOS): captures your phone's microphone and streams it to the desktop app.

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
openmic update     # get the latest version: a download of about 20 MB
openmic uninstall  # remove it
```

There is no need to update by hand: on every system, OpenMic gets new versions ready by itself, and a button offers to restart when one is. Otherwise it takes over the next time you open the app. "Check for updates", under "Settings and details", looks right away.

### AppImage (works on any distro)

An AppImage is a single file that bundles the app and everything it needs — no installation, no package manager required. Download `OpenMic-x86_64.AppImage` from the [Releases page](../../releases), then:

```bash
chmod +x OpenMic-x86_64.AppImage
./OpenMic-x86_64.AppImage
```

Or just make it executable from your file manager's "Properties" dialog and double-click it.

AppImages need FUSE to run. Most distros have it out of the box, but a few need one extra step first:

| Distro family                             | What to do                                                        |
|--------------------------------------------|--------------------------------------------------------------------|
| Ubuntu 22.04+ / Linux Mint 21+ / Pop!\_OS 22.04+ | `sudo apt install libfuse2t64` (or `libfuse2` on older releases) |
| Debian, older Ubuntu/Mint                  | Usually works out of the box                                       |
| Fedora / RHEL / CentOS / Nobara            | `sudo dnf install fuse fuse-libs`                                   |
| Arch / Manjaro / EndeavourOS                | `sudo pacman -S fuse2`                                              |
| openSUSE                                   | `sudo zypper install fuse`                                          |

If you'd rather not install FUSE at all, run the AppImage in extract-and-run mode instead:

```bash
./OpenMic-x86_64.AppImage --appimage-extract-and-run
```

**Audio backend:** OpenMic creates the virtual microphone through PipeWire's PulseAudio compatibility layer (`pactl`). This ships by default on current Ubuntu, Fedora, and Arch — if your distro still uses plain PulseAudio (no PipeWire), the app needs `pactl` on your `PATH`, which PulseAudio also provides, so it should still work.

These packages don't update themselves: get the new file when a version comes out. The installer above does.

### Debian / Ubuntu package

A `.deb` is published on the [Releases page](../../releases) alongside the AppImage. It needs Ubuntu 22.04 or Debian 12 or newer, adds a launcher entry, and pulls in what it needs through your package manager:

```bash
sudo apt install ./openmic_*_amd64.deb
```

### Arch Linux

[`desktop-rs/packaging/aur`](desktop-rs/packaging/aur) has a `PKGBUILD`, which builds the app on your computer:

```bash
cd desktop-rs/packaging/aur
makepkg -si
```

### Running in the background

The desktop app registers itself in your system's app launcher the first time it runs (no manual setup). Closing its window minimizes it to the system tray instead of quitting — the server and any connected phone keep running. Right-click the tray icon and choose "Quit" to actually quit. Turn on "Start with the system" under "Settings and details" to have it launch on login; if the microphone was on when you last used it, it comes back on by itself.

If your desktop environment has no system tray (some minimal Wayland setups), closing the window quits the app normally instead.

## Installing on Android / iOS

On Android:

1. Open OpenMic on the computer and click **Get the phone app**.
2. Point the phone's camera at the code and open the link. The app downloads.
3. Open the downloaded file. If the phone asks, allow installing apps from this source.
4. If Play Protect says it doesn't know the app, open the details and choose to install anyway. There is no need to turn it off.
5. Open OpenMic on the phone, pick your computer and confirm the PIN.

After installing, you can take that permission back from the browser: OpenMic keeps working. Reading this on the phone? [Download it directly](../../releases/download/android-latest/OpenMic.apk).

**Updates** come from inside the app: when there is a new version, an "Update OpenMic" button appears; tap it and the app downloads and installs it over itself. The first time, Android asks you to allow it. The app closes when it finishes: open it again, everything is as you left it. Checking for and downloading updates is the only time the app contacts the internet.

While streaming, the Android app shows a persistent "OpenMic ativo" notification. This isn't optional — it runs a foreground service so Android doesn't suspend microphone capture when you lock your screen or switch apps. It goes away when you disconnect.

iOS isn't distributed yet: signing and TestFlight need a paid Apple Developer account, which this project doesn't have. CI compiles the iOS app on every push, and you can build and install it yourself from a Mac with a free Apple ID — see [docs/ios-sideload.md](docs/ios-sideload.md).

## While you're connected

- **Hear yourself**: click "Test microphone" on the computer to hear exactly what others would. Use headphones, or the phone picks up its own sound and echoes.
- **Audio quality**: the phone offers 16, 24 and 48 kbps (default), which is still very little for WiFi. Lower survives a congested network. Your choice is remembered.
- **Who is listening**: the desktop app says which program is using the microphone, and warns when your call app is on a different one.
- **Connection quality**: the desktop app shows the audio level, bandwidth and packet loss live — that's how you tell "the WiFi is bad" apart from "the microphone is bad".
- **Background noise**: the computer removes it with [RNNoise](https://github.com/xiph/rnnoise), a small neural network trained to keep only the voice, so typing and fans go too. Everything runs on your computer. For music, or with the phone far away, turn off "Strong noise reduction" under "Settings and details". On Macs with Intel processors or older versions of macOS, where RNNoise isn't available, a simpler reduction is used.
- **Dropouts**: every bit of voice is sent twice, so a short WiFi loss usually isn't heard at all. Audio frames are played in sequence order, and a lost frame is reconstructed by the codec instead of clicking. The buffer adapts to your WiFi: around 20 ms on a good network, more on a bad one, and it shrinks back after a stall instead of leaving the microphone delayed.
- **No time limit**: if the WiFi drops or the computer restarts, the phone reconnects by itself, for up to 30 minutes.
- **Only your phone**: the desktop accepts audio exclusively from a device that completed pairing, so nothing else on the WiFi can push sound into your virtual microphone.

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

The `desktop/` folder holds the previous desktop app, in Python, which moves itself to this one. The protocol between the two apps is documented in [docs/protocol.md](docs/protocol.md). Both test suites run on every push and pull request, the desktop one on Linux, Windows and macOS.

### Made with

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)

### Publishing a change

Merge it to `main`; there is nothing to build or upload. A change under `desktop-rs/` is built, tested and published for every system, and installs get it by themselves; one under `mobile/` is built, signed and published as an APK. Tags (`v1.2.3`) are only needed for a new AppImage and `.deb`.

---

# Tutorial Português OpenMic 🇧🇷

Transforme seu Android ou iPhone em um microfone sem fio para Linux, Windows e Mac pela sua rede WiFi — uma alternativa ao WoMic e AudioRelay mantida ativamente. Grátis e sem limite de tempo.

<p align="center">
  <img src="docs/images/desktop.png" alt="O app do computador, mostrando qual programa está usando o microfone" height="420">
  &nbsp;
  <img src="docs/images/phone.png" alt="O app do celular, no ar" height="420">
</p>

- **App desktop** (Linux, Windows, macOS): fornece um microfone virtual e recebe o áudio transmitido pelo celular.
- **App mobile** (Android e iOS): captura o microfone do celular e transmite para o app desktop.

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
openmic update     # pegar a versão mais nova: um download de uns 20 MB
openmic uninstall  # remover
```

Não precisa atualizar na mão: em qualquer sistema, o OpenMic deixa a versão nova pronta sozinho e mostra um botão para reiniciar. Se você não clicar, ela entra na próxima vez que abrir o app. O "Buscar atualização", em "Ajustes e detalhes", procura na hora.

### AppImage (funciona em qualquer distro)

Um AppImage é um único arquivo que já vem com o app e tudo que ele precisa — sem instalação, sem depender de gerenciador de pacotes. Baixe o `OpenMic-x86_64.AppImage` na [página de Releases](../../releases) e depois:

```bash
chmod +x OpenMic-x86_64.AppImage
./OpenMic-x86_64.AppImage
```

Ou simplesmente marque como executável pelas propriedades do arquivo no seu gerenciador de arquivos e dê dois cliques.

AppImages precisam do FUSE pra rodar. A maioria das distros já vem com ele, mas algumas precisam de um passo extra antes:

| Família da distro                           | O que fazer                                                        |
|--------------------------------------------|--------------------------------------------------------------------|
| Ubuntu 22.04+ / Linux Mint 21+ / Pop!\_OS 22.04+ | `sudo apt install libfuse2t64` (ou `libfuse2` em versões mais antigas) |
| Debian, Ubuntu/Mint mais antigos           | Geralmente já funciona sem fazer nada                               |
| Fedora / RHEL / CentOS / Nobara            | `sudo dnf install fuse fuse-libs`                                   |
| Arch / Manjaro / EndeavourOS                | `sudo pacman -S fuse2`                                              |
| openSUSE                                   | `sudo zypper install fuse`                                          |

Se preferir não instalar o FUSE, dá pra rodar o AppImage em modo de extração-e-execução:

```bash
./OpenMic-x86_64.AppImage --appimage-extract-and-run
```

**Backend de áudio:** o OpenMic cria o microfone virtual através da camada de compatibilidade PulseAudio do PipeWire (`pactl`). Isso já vem por padrão no Ubuntu, Fedora e Arch atuais — se sua distro ainda usa PulseAudio puro (sem PipeWire), o app só precisa do `pactl` disponível no `PATH`, que o PulseAudio também fornece, então deve funcionar do mesmo jeito.

Esses pacotes não se atualizam sozinhos: baixe o arquivo novo quando sair versão. O instalador acima atualiza.

### Pacote Debian / Ubuntu

Um `.deb` é publicado na [página de Releases](../../releases) junto com o AppImage. Ele pede Ubuntu 22.04 ou Debian 12 ou mais novo, cria o atalho no menu e instala o que precisa pelo seu gerenciador de pacotes:

```bash
sudo apt install ./openmic_*_amd64.deb
```

### Arch Linux

O [`desktop-rs/packaging/aur`](desktop-rs/packaging/aur) tem um `PKGBUILD`, que compila o app no seu computador:

```bash
cd desktop-rs/packaging/aur
makepkg -si
```

### Rodando em segundo plano

O app desktop se registra sozinho no menu de aplicativos do sistema na primeira vez que roda (sem configuração manual). Fechar a janela minimiza pra bandeja do sistema em vez de sair — o servidor e qualquer celular conectado continuam rodando. Clique com o botão direito no ícone da bandeja e escolha "Sair" pra realmente encerrar. Ligue "Iniciar com o sistema" em "Ajustes e detalhes" pra ele abrir sozinho no login; se o microfone estava ligado na última vez, ele volta ligado.

Se o seu ambiente desktop não tiver bandeja do sistema (alguns setups mínimos de Wayland), fechar a janela encerra o app normalmente.

## Instalando no Android / iOS

No Android:

1. Abra o OpenMic no computador e clique em **Baixar no celular**.
2. Aponte a câmera do celular para o código e abra o link. O app é baixado.
3. Abra o arquivo baixado. Se o celular pedir, permita instalar apps desta fonte.
4. Se o Play Protect avisar que não conhece o app, abra os detalhes e escolha instalar assim mesmo. Não precisa desativar nada.
5. Abra o OpenMic no celular, escolha o seu computador e confirme o PIN.

Depois de instalar, você pode tirar essa permissão do navegador: o OpenMic continua funcionando. Está lendo isto no celular? [Baixe direto](../../releases/download/android-latest/OpenMic.apk).

As **atualizações** vêm de dentro do app: quando sai versão nova, aparece o botão "Atualizar o OpenMic"; toque nele e o app baixa e instala por cima dele mesmo. Na primeira vez, o Android pede sua permissão. O app fecha quando termina: abra de novo, e está tudo como você deixou. Buscar e baixar atualizações é a única vez que o app acessa a internet.

Enquanto transmite, o app Android mostra uma notificação persistente "OpenMic ativo". Isso não é opcional — ela roda um serviço em foreground pra o Android não suspender a captura do microfone quando você trava a tela ou troca de app. Some quando você desconecta.

O iOS ainda não é distribuído: assinar e publicar no TestFlight exige conta paga de Apple Developer, que o projeto não tem. O CI compila o app iOS em todo push, e você mesmo pode instalar pelo Mac com um Apple ID gratuito — veja [docs/ios-sideload.md](docs/ios-sideload.md).

## Enquanto estiver conectado

- **Ouça a si mesmo**: clique em "Testar microfone" no computador para ouvir exatamente o que os outros ouviriam. Use fone, senão o celular capta o próprio som e dá eco.
- **Qualidade do áudio**: o celular oferece 16, 24 e 48 kbps (padrão), que ainda é bem pouco para o WiFi. Menor aguenta rede congestionada. A escolha fica salva.
- **Quem está ouvindo**: o app do computador diz qual programa está usando o microfone e avisa quando o app da chamada está em outro.
- **Qualidade da conexão**: o app do computador mostra o nível do áudio, a banda e a perda de pacotes ao vivo — é assim que você separa "o WiFi está ruim" de "o microfone está ruim".
- **Ruído de fundo**: o computador tira com o [RNNoise](https://github.com/xiph/rnnoise), uma pequena rede neural treinada para deixar só a voz, então teclado e ventilador também somem. Tudo roda no seu computador. Para música, ou com o celular longe, desligue "Redução forte" em "Ajustes e detalhes". Em Macs com processador Intel ou versões antigas do macOS, onde o RNNoise não está disponível, é usada uma redução mais simples.
- **Cortes no áudio**: cada pedaço de voz é enviado duas vezes, então uma perda curta do WiFi geralmente nem é ouvida. Os quadros são tocados em ordem de sequência, e quadro perdido é reconstruído pelo codec em vez de dar estalo. O buffer se adapta ao seu WiFi: uns 20 ms em rede boa, mais em rede ruim, e volta a encolher depois de uma travada em vez de deixar o microfone atrasado.
- **Sem limite de tempo**: se o WiFi cair ou o computador reiniciar, o celular reconecta sozinho, por até 30 minutos.
- **Só o seu celular**: o computador aceita áudio exclusivamente de um aparelho que concluiu o emparelhamento, então nada mais na rede consegue empurrar som pro seu microfone virtual.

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

A pasta `desktop/` tem o app de computador anterior, em Python, que se troca sozinho por este. O protocolo entre os dois apps está documentado em [docs/protocol.md](docs/protocol.md). Os dois conjuntos de testes rodam em todo push e pull request, o do desktop em Linux, Windows e macOS.

### Feito com

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)

### Publicando uma mudança

Faça o merge na `main`; não há nada para compilar ou subir. Uma mudança em `desktop-rs/` é compilada, testada e publicada para todos os sistemas, e as instalações pegam sozinhas; uma em `mobile/` é compilada, assinada e publicada como APK. Tags (`v1.2.3`) só são necessárias para gerar AppImage e `.deb` novos.
