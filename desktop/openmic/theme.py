"""Colours and stylesheet for the desktop window, light and dark."""

import subprocess
from dataclasses import dataclass

from PySide6.QtCore import Qt
from PySide6.QtGui import QGuiApplication


@dataclass(frozen=True)
class Theme:
    window: str
    card: str
    border: str
    text: str
    muted: str
    accent: str
    on_accent: str
    error: str


DARK = Theme(
    window="#14191a",
    card="#1d2425",
    border="#2d3738",
    text="#e8eeee",
    muted="#93a3a4",
    accent="#35c2ae",
    on_accent="#06201c",
    error="#f0796f",
)

LIGHT = Theme(
    window="#f2f5f5",
    card="#ffffff",
    border="#d8e0e0",
    text="#172021",
    muted="#5a6b6c",
    accent="#0b8071",
    on_accent="#ffffff",
    error="#b8352b",
)


def current() -> Theme:
    """The theme matching the desktop's light/dark preference."""
    scheme = QGuiApplication.styleHints().colorScheme()
    if scheme == Qt.ColorScheme.Unknown:
        return DARK if _gsettings_prefers_dark() else LIGHT
    return DARK if scheme == Qt.ColorScheme.Dark else LIGHT


def _gsettings_prefers_dark() -> bool:
    """Window managers without a desktop around them (Hyprland, Sway, i3)
    don't tell Qt; their users set the preference here, for GTK apps."""
    try:
        result = subprocess.run(
            ["gsettings", "get", "org.gnome.desktop.interface", "color-scheme"],
            capture_output=True,
            text=True,
            timeout=1,
        )
    except (OSError, subprocess.SubprocessError):
        return False
    return "prefer-dark" in result.stdout


def stylesheet(theme: Theme) -> str:
    return f"""
    QWidget {{ color: {theme.text}; font-size: 14px; }}
    QWidget#window, QScrollArea, QWidget#content {{ background: {theme.window}; border: none; }}
    QFrame#card {{
        background: {theme.card};
        border: 1px solid {theme.border};
        border-radius: 12px;
    }}
    QFrame#card QLabel, QCheckBox {{ background: transparent; }}
    QLabel#title {{ font-size: 20px; font-weight: 600; }}
    QLabel#pin {{ font-size: 40px; font-weight: 700; color: {theme.accent}; }}
    QLabel#heading {{ font-weight: 600; }}
    QLabel#muted {{ color: {theme.muted}; }}
    QLabel#error {{ color: {theme.error}; }}
    QPushButton {{
        background: transparent;
        border: 1px solid {theme.border};
        border-radius: 8px;
        padding: 7px 14px;
    }}
    QPushButton:hover, QPushButton:focus {{ border-color: {theme.accent}; }}
    QPushButton:disabled {{ color: {theme.muted}; }}
    QToolButton {{ background: transparent; border: none; color: {theme.muted}; padding: 4px 0; }}
    QToolButton:hover, QToolButton:focus {{ color: {theme.text}; }}
    QScrollBar:vertical {{ background: transparent; width: 10px; margin: 2px; }}
    QScrollBar::handle:vertical {{
        background: {theme.border}; border-radius: 3px; min-height: 32px;
    }}
    QScrollBar::add-line, QScrollBar::sub-line {{ height: 0; }}
    QScrollBar::add-page, QScrollBar::sub-page {{ background: transparent; }}
    QSlider::groove:horizontal {{ height: 4px; border-radius: 2px; background: {theme.border}; }}
    QSlider::sub-page:horizontal {{ background: {theme.accent}; border-radius: 2px; }}
    QSlider::handle:horizontal {{
        width: 16px; height: 16px; margin: -6px 0;
        border-radius: 8px; background: {theme.accent};
    }}
    QListWidget, QTextEdit, QSpinBox {{
        background: {theme.window};
        border: 1px solid {theme.border};
        border-radius: 8px;
        padding: 4px;
    }}
    QListWidget::item {{ padding: 6px; border-radius: 6px; }}
    QListWidget::item:selected {{ background: {theme.accent}; color: {theme.on_accent}; }}
    """
