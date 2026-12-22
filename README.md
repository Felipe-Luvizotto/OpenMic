# English Tutorial OpenMic 🇺🇸

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Tests](../../actions/workflows/tests.yml/badge.svg)](../../actions/workflows/tests.yml)

Turn your Android or iPhone into a wireless microphone for Linux, Windows and Mac over your WiFi network — an actively maintained alternative to WoMic and AudioRelay. Free, with no time limit.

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

On every system there is also a "Check for updates" button in the app, under "Settings and details".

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

The AppImage bundles libopus, which it uses to decode the audio, so you don't need to install it yourself.

### Debian / Ubuntu package

A `.deb` is published on the [Releases page](../../releases) alongside the AppImage. It installs to `/opt/openmic`, adds a launcher entry, and pulls in `libopus0`, `libpulse0` and `pulseaudio-utils` through your package manager:

```bash
sudo apt install ./openmic_*_amd64.deb
```

### Arch Linux

A `PKGBUILD` lives in [`desktop/packaging/aur`](desktop/packaging/aur). It runs the app from source against Arch's own Python packages instead of a bundled copy:

```bash
cd desktop/packaging/aur
makepkg -si
```

It needs `python-opuslib` from the AUR (`yay -S python-opuslib`, or build it the same way) — without it the desktop can't decode the phone's audio.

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

After installing, you can take that permission back from the browser: OpenMic keeps working, and only asks again when you install an update. Reading this on the phone? [Download it directly](../../releases/download/android-latest/OpenMic.apk).

When a newer version is out, the app shows a button to download it; that check is the only time it contacts the internet.

While streaming, the Android app shows a persistent "OpenMic ativo" notification. This isn't optional — it runs a foreground service so Android doesn't suspend microphone capture when you lock your screen or switch apps. It goes away when you disconnect.

iOS isn't distributed yet: signing and TestFlight need a paid Apple Developer account, which this project doesn't have. CI compiles the iOS app on every push, and you can build and install it yourself from a Mac with a free Apple ID — see [docs/ios-sideload.md](docs/ios-sideload.md).

## While you're connected

- **Hear yourself**: click "Test microphone" on the computer to hear exactly what others would. Use headphones, or the phone picks up its own sound and echoes.
- **Audio quality**: the phone offers 16, 24 (default) and 48 kbps. Lower survives a congested network; higher sounds better when the WiFi can carry it. Your choice is remembered.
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

Merge it to `main`; there is nothing to build or upload. A change under `desktop-rs/` is built, tested and published for every system, and installs get it with "Check for updates"; one under `mobile/` is built, signed and published as an APK. Tags (`v1.2.3`) are only needed for a new AppImage and `.deb`.

---

# Tutorial Português OpenMic 🇧🇷

Transforme seu Android ou iPhone em um microfone sem fio para Linux, Windows e Mac pela sua rede WiFi — uma alternativa ao WoMic e AudioRelay mantida ativamente. Grátis e sem limite de tempo.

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

Em qualquer sistema, o app também tem um botão "Buscar atualização", em "Ajustes e detalhes".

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

O AppImage já inclui a libopus, que ele usa para decodificar o áudio, então você não precisa instalar isso.

### Pacote Debian / Ubuntu

Um `.deb` é publicado na [página de Releases](../../releases) junto com o AppImage. Ele instala em `/opt/openmic`, cria o atalho no menu e resolve `libopus0`, `libpulse0` e `pulseaudio-utils` pelo seu gerenciador de pacotes:

```bash
sudo apt install ./openmic_*_amd64.deb
```

### Arch Linux

Tem um `PKGBUILD` em [`desktop/packaging/aur`](desktop/packaging/aur). Ele roda o app direto do código, usando os pacotes Python do próprio Arch em vez de uma cópia embutida:

```bash
cd desktop/packaging/aur
makepkg -si
```

Precisa do `python-opuslib` do AUR (`yay -S python-opuslib`, ou compile do mesmo jeito) — sem ele o desktop não consegue decodificar o áudio do celular.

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

Depois de instalar, você pode tirar essa permissão do navegador: o OpenMic continua funcionando, e só vai pedir de novo quando você instalar uma atualização. Está lendo isto no celular? [Baixe direto](../../releases/download/android-latest/OpenMic.apk).

Quando sair versão nova, o app mostra um botão para baixar; essa consulta é a única vez que ele acessa a internet.

Enquanto transmite, o app Android mostra uma notificação persistente "OpenMic ativo". Isso não é opcional — ela roda um serviço em foreground pra o Android não suspender a captura do microfone quando você trava a tela ou troca de app. Some quando você desconecta.

O iOS ainda não é distribuído: assinar e publicar no TestFlight exige conta paga de Apple Developer, que o projeto não tem. O CI compila o app iOS em todo push, e você mesmo pode instalar pelo Mac com um Apple ID gratuito — veja [docs/ios-sideload.md](docs/ios-sideload.md).

## Enquanto estiver conectado

- **Ouça a si mesmo**: clique em "Testar microfone" no computador para ouvir exatamente o que os outros ouviriam. Use fone, senão o celular capta o próprio som e dá eco.
- **Qualidade do áudio**: o celular oferece 16, 24 (padrão) e 48 kbps. Menor aguenta rede congestionada; maior soa melhor quando o WiFi dá conta. A escolha fica salva.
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

Faça o merge na `main`; não há nada para compilar ou subir. Uma mudança em `desktop-rs/` é compilada, testada e publicada para todos os sistemas, e as instalações pegam pelo "Buscar atualização"; uma em `mobile/` é compilada, assinada e publicada como APK. Tags (`v1.2.3`) só são necessárias para gerar AppImage e `.deb` novos.
