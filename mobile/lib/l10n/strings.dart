import 'dart:io';

/// UI strings in Portuguese and English.
///
/// The two apps ship the same two
/// languages and pick one from the system locale, so a Brazilian user and an
/// English-speaking user both get a native-language UI out of the same build.
/// Flutter's own `intl`/ARB pipeline would add a codegen step for what is a
/// two-language, ~35-string surface.
class Strings {
  static const String defaultLanguage = 'en';
  static const List<String> supportedLanguages = <String>['en', 'pt'];

  static String _language = defaultLanguage;

  static String get language => _language;

  /// Force a language. Unsupported codes fall back to [defaultLanguage].
  static void setLanguage(String language) {
    _language = supportedLanguages.contains(language) ? language : defaultLanguage;
  }

  /// Map a locale string like `pt_BR.UTF-8` to a supported language code.
  static String? normalizeLanguage(String? locale) {
    if (locale == null || locale.isEmpty) return null;
    final code = locale.split('.').first.split('_').first.split('-').first.trim().toLowerCase();
    return supportedLanguages.contains(code) ? code : null;
  }

  /// Pick the language for [locale], defaulting when it isn't supported.
  static String detectLanguage(String? locale) {
    return normalizeLanguage(locale) ?? defaultLanguage;
  }

  /// Follow the device locale. Called once at startup.
  static void initFromPlatform() {
    String? locale;
    try {
      locale = Platform.localeName;
    } on Object {
      // Some platforms/test harnesses don't expose a locale; the default is
      // a fine answer and this must never block app startup.
      locale = null;
    }
    setLanguage(detectLanguage(locale));
  }

  /// Translate [key], replacing `{placeholder}` with [vars] entries.
  ///
  /// An unknown key returns the key itself: a missing string should look
  /// wrong on screen, not crash the app mid-call.
  static String tr(String key, [Map<String, Object?>? vars]) {
    final template = _strings[_language]?[key] ?? _strings[defaultLanguage]?[key];
    if (template == null) return key;
    if (vars == null || vars.isEmpty) return template;
    var out = template;
    vars.forEach((name, value) {
      out = out.replaceAll('{$name}', '$value');
    });
    return out;
  }

  static const Map<String, Map<String, String>> _strings = <String, Map<String, String>>{
    'en': <String, String>{
      'found_computers': 'Computers found on the network',
      'searching': 'Searching... open OpenMic on the computer and turn its microphone on.',
      'or_manual': 'Type the address instead',
      'computer_ip': 'Computer address',
      'port': 'Port',
      'connect': 'Connect',
      'disconnect': 'Disconnect',
      'mute': 'Mute',
      'unmute': 'Unmute',
      'invalid_address': 'Enter a valid IP and port',
      'mic_permission_denied': 'Microphone permission denied',
      'server_no_reply': 'The server did not reply — check the IP and port',
      'invalid_response': 'Invalid response from the server',
      'unexpected_response': 'Unexpected response from the server: {type}',
      'pair_dialog_title': 'Pair device',
      'pair_dialog_body': 'Confirm the PIN on the computer:',
      'cancel': 'Cancel',
      'confirm': 'Confirm',
      'pair_failed': 'Could not confirm pairing',
      'reconnect_gave_up': 'Reached the maximum number of reconnect attempts',
      'reconnecting_lost': 'Looking for the computer. It comes back by itself.',
      'replaced': 'Another phone took over this microphone',
      'update_check': 'Check for updates',
      'update_checking': 'Checking...',
      'update_none': 'You have the latest version ({version})',
      'update_no_answer': 'Could not check. You have version {version}',
      'version': 'Version {version}',
      'update_available': 'Update OpenMic',
      'update_downloading': 'Downloading... {percent}%',
      'update_installing': 'Installing. Open OpenMic again when it closes.',
      'update_failed': 'It did not work. Download with the browser',
      'permission_title': 'Updates from inside the app',
      'permission_why': 'When there is a new version, OpenMic itself downloads and installs it, so you never '
          'have to look for the file again. For that, Android needs you to allow OpenMic to install apps.',
      'permission_only': 'It is only for that: OpenMic installs nothing but its own updates, and only after you '
          'tap the update button. On the next screen, turn on “Allow from this source”.',
      'permission_open_source': 'OpenMic is open source. If in doubt, anyone can check everything it does.',
      'permission_see_code': 'See the code on GitHub',
      'permission_later': 'Not now',
      'reconnecting_attempt': 'Attempt {attempt}/{max}',
      'unpair_menu': 'Unpair this device',
      'unpair_title': 'Unpair',
      'unpair_body': 'Remove this device\'s credentials? You will have to pair again.',
      'status_disconnected': 'Microphone off',
      'status_disconnected_hint': 'Choose a computer to start',
      'status_connecting': 'Connecting...',
      'status_pairing': 'Waiting for pairing...',
      'status_reconnecting': 'Reconnecting...',
      'status_streaming': 'On air',
      'status_muted': 'Muted',
      'status_error': 'Could not connect',
      'mic_volume': 'Microphone volume',
      'auto_connect': 'Connect by itself',
      'auto_connect_hint': 'To the last computer, when this app opens',
      'listen': 'Listen to the computer',
      'listen_hint': 'Games, music and calls play here',
      'listen_headphones': 'Use headphones, or people on a call hear an echo',
      'listen_failed': 'The computer\'s sound is not coming. Still trying',
      'listen_unsupported': 'This computer\'s system is too old for this',
      'listen_outdated': 'Update OpenMic on the computer to use this',
      'quality_title': 'Audio quality',
      'quality_low': 'Saver',
      'quality_normal': 'Standard',
      'quality_high': 'High',
      'quality_hint': 'Lower uses less WiFi; higher sounds better on a good network.',
    },
    'pt': <String, String>{
      'found_computers': 'Computadores encontrados na rede',
      'searching': 'Procurando... abra o OpenMic no computador e ligue o microfone nele.',
      'or_manual': 'Digitar o endereço',
      'computer_ip': 'Endereço do computador',
      'port': 'Porta',
      'connect': 'Conectar',
      'disconnect': 'Desconectar',
      'mute': 'Mudo',
      'unmute': 'Ativar',
      'invalid_address': 'Informe um IP e porta válidos',
      'mic_permission_denied': 'Permissão de microfone negada',
      'server_no_reply': 'Servidor não respondeu — verifique o IP e porta',
      'invalid_response': 'Resposta inválida do servidor',
      'unexpected_response': 'Resposta inesperada do servidor: {type}',
      'pair_dialog_title': 'Emparelhar dispositivo',
      'pair_dialog_body': 'Confirme o PIN no computador:',
      'cancel': 'Cancelar',
      'confirm': 'Confirmar',
      'pair_failed': 'Falha ao confirmar emparelhamento',
      'reconnect_gave_up': 'Máximo de tentativas de reconexão atingido',
      'reconnecting_lost': 'Procurando o computador. Volta sozinho.',
      'replaced': 'Outro celular assumiu este microfone',
      'update_check': 'Buscar atualização',
      'update_checking': 'Procurando...',
      'update_none': 'Você está na última versão ({version})',
      'update_no_answer': 'Não deu para verificar. Você está na versão {version}',
      'version': 'Versão {version}',
      'update_available': 'Atualizar o OpenMic',
      'update_downloading': 'Baixando... {percent}%',
      'update_installing': 'Instalando. Quando fechar, abra de novo.',
      'update_failed': 'Não deu certo. Baixar pelo navegador',
      'permission_title': 'Atualizações por dentro do app',
      'permission_why': 'Quando sai uma versão nova, é o próprio OpenMic que baixa e instala, e você não precisa '
          'procurar o arquivo de novo. Para isso, o Android precisa que você permita que o OpenMic instale apps.',
      'permission_only': 'É só para isso: o OpenMic não instala nada além das próprias atualizações, e só depois '
          'que você toca no botão de atualizar. Na próxima tela, ligue “Permitir desta fonte”.',
      'permission_open_source': 'O OpenMic tem o código aberto. Na dúvida, qualquer pessoa pode conferir tudo o que ele faz.',
      'permission_see_code': 'Ver o código no GitHub',
      'permission_later': 'Agora não',
      'reconnecting_attempt': 'Tentativa {attempt}/{max}',
      'unpair_menu': 'Desemparelhar dispositivo',
      'unpair_title': 'Desemparelhar',
      'unpair_body': 'Remover as credenciais deste dispositivo? Você precisará emparelhar novamente.',
      'status_disconnected': 'Microfone desligado',
      'status_disconnected_hint': 'Escolha um computador para começar',
      'status_connecting': 'Conectando...',
      'status_pairing': 'Aguardando emparelhamento...',
      'status_reconnecting': 'Reconectando...',
      'status_streaming': 'No ar',
      'status_muted': 'No mudo',
      'status_error': 'Não foi possível conectar',
      'mic_volume': 'Volume do microfone',
      'auto_connect': 'Conectar sozinho',
      'auto_connect_hint': 'No último computador, ao abrir o app',
      'listen': 'Ouvir o som do PC',
      'listen_hint': 'Jogos, música e chamadas tocam aqui',
      'listen_headphones': 'Use fone, senão quem está na chamada ouve eco',
      'listen_failed': 'O som do PC não está chegando. Tentando de novo',
      'listen_unsupported': 'O sistema deste computador é antigo demais para isso',
      'listen_outdated': 'Atualize o OpenMic no computador para usar',
      'quality_title': 'Qualidade do áudio',
      'quality_low': 'Econômica',
      'quality_normal': 'Padrão',
      'quality_high': 'Alta',
      'quality_hint': 'Menor consome menos WiFi; maior soa melhor em rede boa.',
    },
  };
}
