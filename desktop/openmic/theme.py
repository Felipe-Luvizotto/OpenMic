"""Colours and stylesheet for the desktop window."""

from dataclasses import dataclass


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


# Black, white and red, after the artwork in assets/background.png.
THEME = Theme(
    window="#121013",
    card="rgba(18, 16, 19, 0.86)",
    border="#3a3035",
    text="#f6f2f3",
    muted="#b3a7aa",
    accent="#f0182d",
    on_accent="#ffffff",
    error="#ff8a80",
)


def stylesheet(theme: Theme) -> str:
    return f"""
    QWidget {{ color: {theme.text}; font-size: 14px; }}
    QDialog#dialog {{ background: {theme.window}; }}
QWidget#window, QScrollArea, QWidget#content {{ background: transparent; border: none; }}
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
    QToolButton {{
        background: {theme.card}; border: 1px solid {theme.border}; border-radius: 12px;
        color: {theme.text}; padding: 7px 14px 7px 8px;
    }}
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
