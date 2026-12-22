"""Interface strings in Portuguese and English.

The apps are used on both sides of a bilingual README, so the UI follows the
system locale instead of being hardcoded to one language. Gettext/.mo files
would need a compile step in the AppImage build for a two-language, ~50-string
surface — a plain dict keeps the build a single PyInstaller call.

Set ``OPENMIC_LANG=pt`` or ``OPENMIC_LANG=en`` to override the detection.
"""

import os
from typing import Optional

DEFAULT_LANGUAGE = "en"
SUPPORTED_LANGUAGES = ("en", "pt")

_STRINGS: dict[str, dict[str, str]] = {
    "en": {
        "noise_suppression": "Background noise reduction",
        "voice_only": "Strong noise reduction (voice only)",
        "voice_only_hint": "Also removes typing and other sudden noises. "
        "Turn it off for music, or if your voice gets cut off from far away.",
        "autostart": "Start with the system",
        "group_devices": "Paired devices",
        "confirm_title": "Confirm",
        "confirm_unpair_all": "Remove every paired device?",
        "log_listening": "Listening on {host}:{port} (UDP)",
        "log_mdns": "Advertising on the network via mDNS (automatic discovery)",
        "log_device_connected": "Device connected: {name} ({ip})",
        "log_device_disconnected": "Device disconnected: {ip}",
        "log_pairing_request": "Pairing request from {ip} — PIN: {pin}",
        "log_unpaired": "Device unpaired: {name}",
        "log_unpaired_all": "Every device was unpaired",
        "error_server": "Failed to start the server: {error}",
        "error_virtual_mic": "Failed to create the virtual microphone: {error}",
        "error_audio_output": "Failed to open the audio output: {error}",
        "error_autostart": "Failed to configure autostart: {error}",
        "tray_show": "Show",
        "tray_quit": "Quit",
        "tray_minimized": "Still running in the tray. Click the icon to open it again.",
        "mic_toggle": "Turn the microphone on or off",
        "status_off": "Microphone off",
        "status_off_hint": "Click the microphone to turn it on",
        "status_waiting": "Waiting for the phone",
        "status_waiting_hint": "Open OpenMic on the phone and pick this computer, or type {ip}",
        "status_connected": "On air: {name}",
        "status_connected_hint": "Choose “{mic}” as the microphone in your call app",
        "status_stalled": "No audio from {name}",
        "status_stalled_hint": "The phone stopped sending. Check its WiFi and the app.",
        "status_pairing": "Confirm this PIN on the phone",
        "gain": "Volume",
        "port": "Port (turn the microphone off to change it)",
        "remove_selected": "Remove selected",
        "remove_all": "Remove all",
        "no_devices": "No phone paired yet",
        "addresses": "Addresses of this computer",
        "advanced": "Settings and details",
        "phone_app": "Get the phone app",
        "phone_app_scan": "Point the phone's camera here",
        "phone_app_steps": "1. Open the link the camera shows and download the file.\n"
        "2. Open the file. If the phone asks, allow installing apps from this source.\n"
        "3. If Play Protect says it doesn't know the app, open the details and choose "
        "to install anyway. There is no need to turn it off.\n"
        "4. Open OpenMic on the phone, pick this computer and confirm the PIN.",
        "phone_app_android": "Android only, on the same WiFi as this computer.",
        "quality_good": "Good connection",
        "quality_fair": "Unstable connection",
        "quality_poor": "Poor connection",
        "quality_line": "{quality} · {bitrate:.0f} kbps · {loss:.1f}% lost",
        "quality_detail": "Buffer {buffer:.0f} ms · jitter {jitter:.0f} ms · {lost} packets lost",
        "update": "Check for updates",
        "update_checking": "Checking...",
        "update_none": "OpenMic is already up to date.",
        "update_done": "Updated. Restart OpenMic to use the new version.",
        "update_failed": "Could not update: {error}",
        "update_restart": "Restart to finish updating",
        "update_not_managed": "This copy was not installed by OpenMic's installer; update it the way you installed it.",
        "error_no_cable": "This system needs a free virtual audio cable, installed once. Get it, restart the computer if asked, and turn the microphone on.",
        "get_cable": "Get the audio cable",
        "error_output_lost": "The system audio stopped: {error}",
    },
    "pt": {
        "noise_suppression": "Redução de ruído de fundo",
        "voice_only": "Redução forte (só a voz)",
        "voice_only_hint": "Também tira teclado e outros barulhos repentinos. "
        "Desligue para música, ou se a voz cortar com o celular longe.",
        "autostart": "Iniciar com o sistema",
        "group_devices": "Dispositivos emparelhados",
        "confirm_title": "Confirmar",
        "confirm_unpair_all": "Remover todos os dispositivos emparelhados?",
        "log_listening": "Ouvindo em {host}:{port} (UDP)",
        "log_mdns": "Anunciando na rede via mDNS (descoberta automática)",
        "log_device_connected": "Dispositivo conectado: {name} ({ip})",
        "log_device_disconnected": "Dispositivo desconectado: {ip}",
        "log_pairing_request": "Solicitação de emparelhamento de {ip} — PIN: {pin}",
        "log_unpaired": "Dispositivo desemparelhado: {name}",
        "log_unpaired_all": "Todos os dispositivos foram desemparelhados",
        "error_server": "Erro ao iniciar servidor: {error}",
        "error_virtual_mic": "Falha ao criar microfone virtual: {error}",
        "error_audio_output": "Falha ao abrir saída de áudio: {error}",
        "error_autostart": "Falha ao configurar início automático: {error}",
        "tray_show": "Mostrar",
        "tray_quit": "Sair",
        "tray_minimized": "Continua rodando na bandeja. Clique no ícone para abrir de novo.",
        "mic_toggle": "Ligar ou desligar o microfone",
        "status_off": "Microfone desligado",
        "status_off_hint": "Clique no microfone para ligar",
        "status_waiting": "Aguardando o celular",
        "status_waiting_hint": "Abra o OpenMic no celular e escolha este computador, ou digite {ip}",
        "status_connected": "No ar: {name}",
        "status_connected_hint": "Escolha “{mic}” como microfone no app da chamada",
        "status_stalled": "Sem áudio de {name}",
        "status_stalled_hint": "O celular parou de enviar. Confira o WiFi e o app.",
        "status_pairing": "Confirme este PIN no celular",
        "gain": "Volume",
        "port": "Porta (desligue o microfone para mudar)",
        "remove_selected": "Remover selecionado",
        "remove_all": "Remover todos",
        "no_devices": "Nenhum celular emparelhado",
        "addresses": "Endereços deste computador",
        "advanced": "Ajustes e detalhes",
        "phone_app": "Baixar no celular",
        "phone_app_scan": "Aponte a câmera do celular para cá",
        "phone_app_steps": "1. Abra o link que a câmera mostrar e baixe o arquivo.\n"
        "2. Abra o arquivo. Se o celular pedir, permita instalar apps desta fonte.\n"
        "3. Se o Play Protect avisar que não conhece o app, abra os detalhes e escolha "
        "instalar assim mesmo. Não precisa desativar nada.\n"
        "4. Abra o OpenMic no celular, escolha este computador e confirme o PIN.",
        "phone_app_android": "Só para Android, no mesmo WiFi deste computador.",
        "quality_good": "Conexão boa",
        "quality_fair": "Conexão instável",
        "quality_poor": "Conexão ruim",
        "quality_line": "{quality} · {bitrate:.0f} kbps · {loss:.1f}% perdido",
        "quality_detail": "Buffer {buffer:.0f} ms · jitter {jitter:.0f} ms · {lost} pacotes perdidos",
        "update": "Buscar atualização",
        "update_checking": "Buscando...",
        "update_none": "O OpenMic já está atualizado.",
        "update_done": "Atualizado. Reinicie o OpenMic para usar a versão nova.",
        "update_failed": "Não foi possível atualizar: {error}",
        "update_restart": "Reiniciar para concluir",
        "update_not_managed": "Esta cópia não foi instalada pelo instalador do OpenMic; atualize do mesmo jeito que instalou.",
        "error_no_cable": "Este sistema precisa de um cabo de áudio virtual, grátis, instalado uma vez só. Baixe, reinicie o computador se ele pedir e ligue o microfone.",
        "get_cable": "Baixar o cabo de áudio",
        "error_output_lost": "O áudio do sistema parou: {error}",
    },
}

_LOCALE_ENV_VARS = ("OPENMIC_LANG", "LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE")

_language = DEFAULT_LANGUAGE


def normalize_language(value: Optional[str]) -> Optional[str]:
    """Map a locale string like ``pt_BR.UTF-8`` to a supported language code."""
    if not value:
        return None
    code = value.split(".")[0].split("_")[0].split("-")[0].strip().lower()
    return code if code in SUPPORTED_LANGUAGES else None


def detect_language(environ: Optional[dict] = None) -> str:
    """First supported language named by the environment, else the default."""
    env = os.environ if environ is None else environ
    for name in _LOCALE_ENV_VARS:
        language = normalize_language(env.get(name))
        if language:
            return language
    return DEFAULT_LANGUAGE


def set_language(language: str) -> None:
    """Force a language. Unsupported codes fall back to the default."""
    global _language
    _language = language if language in SUPPORTED_LANGUAGES else DEFAULT_LANGUAGE


def get_language() -> str:
    return _language


def tr(key: str, **kwargs) -> str:
    """Translate ``key``, interpolating ``kwargs``.

    An unknown key returns the key itself rather than raising: a missing
    string should look wrong in the UI, not crash the app mid-session.
    """
    template = _STRINGS[_language].get(key) or _STRINGS[DEFAULT_LANGUAGE].get(key)
    if template is None:
        return key
    try:
        return template.format(**kwargs)
    except (KeyError, IndexError):
        return template


set_language(detect_language())
