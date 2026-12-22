"""Custom-painted widgets: the on/off microphone, switches and the level meter."""

from collections import deque

from PySide6.QtCore import QPointF, QRectF, QSize, Qt
from PySide6.QtGui import QColor, QPainter, QPen
from PySide6.QtWidgets import QAbstractButton, QCheckBox, QSizePolicy, QWidget

from .theme import Theme


class MicButton(QAbstractButton):
    """Round microphone; filled while on. Space/Enter work like a click."""

    def __init__(self, theme: Theme):
        super().__init__()
        self._theme = theme
        self.setCheckable(True)
        self.setCursor(Qt.PointingHandCursor)
        self.setFixedSize(self.sizeHint())

    def sizeHint(self) -> QSize:
        return QSize(104, 104)

    def set_theme(self, theme: Theme) -> None:
        self._theme = theme
        self.update()

    def paintEvent(self, event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        accent = QColor(self._theme.accent)
        circle = QRectF(self.rect()).adjusted(8, 8, -8, -8)

        if self.hasFocus():
            painter.setPen(QPen(accent, 2))
            painter.setBrush(Qt.NoBrush)
            painter.drawEllipse(circle.adjusted(-5, -5, 5, 5))

        on = self.isChecked()
        fill = accent if on else QColor(self._theme.window)
        if self.isDown():
            fill = fill.darker(112)
        outline = accent if on or self.underMouse() else QColor(self._theme.border)
        painter.setPen(QPen(outline, 2))
        painter.setBrush(fill)
        painter.drawEllipse(circle)

        glyph = QColor(self._theme.on_accent if on else self._theme.muted)
        center = circle.center()
        painter.setPen(Qt.NoPen)
        painter.setBrush(glyph)
        painter.drawRoundedRect(QRectF(center.x() - 8, center.y() - 24, 16, 30), 8, 8)
        painter.setBrush(Qt.NoBrush)
        painter.setPen(QPen(glyph, 3.5, Qt.SolidLine, Qt.RoundCap))
        # The holder: the lower half of a circle, then the stand.
        painter.drawArc(QRectF(center.x() - 15, center.y() - 16, 30, 30), 180 * 16, 180 * 16)
        painter.drawLine(QPointF(center.x(), center.y() + 14), QPointF(center.x(), center.y() + 22))
        painter.drawLine(
            QPointF(center.x() - 8, center.y() + 22), QPointF(center.x() + 8, center.y() + 22)
        )


class Switch(QCheckBox):
    """A checkbox drawn as a sliding switch, label on the left."""

    _TRACK = QSize(38, 22)

    def __init__(self, text: str, theme: Theme):
        super().__init__(text)
        self._theme = theme
        self.setCursor(Qt.PointingHandCursor)

    def set_theme(self, theme: Theme) -> None:
        self._theme = theme
        self.update()

    def sizeHint(self) -> QSize:
        text_width = self.fontMetrics().horizontalAdvance(self.text())
        return QSize(text_width + 12 + self._TRACK.width() + 4, self._TRACK.height() + 6)

    def hitButton(self, position) -> bool:
        return self.rect().contains(position)

    def paintEvent(self, event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        painter.setPen(QColor(self._theme.text))
        painter.drawText(self.rect(), Qt.AlignVCenter | Qt.AlignLeft, self.text())

        on = self.isChecked()
        accent = QColor(self._theme.accent)
        track = QRectF(
            self.width() - self._TRACK.width() - 2,
            (self.height() - self._TRACK.height()) / 2,
            self._TRACK.width(),
            self._TRACK.height(),
        )
        outline = self._theme.muted
        if on or self.underMouse():
            outline = self._theme.accent
        if self.hasFocus():
            outline = self._theme.text
        painter.setPen(QPen(QColor(outline), 1.5))
        painter.setBrush(accent if on else QColor(self._theme.window))
        painter.drawRoundedRect(track, track.height() / 2, track.height() / 2)

        knob = 14
        x = track.right() - knob - 4 if on else track.left() + 4
        painter.setPen(Qt.NoPen)
        painter.setBrush(QColor(self._theme.on_accent if on else self._theme.muted))
        painter.drawEllipse(QRectF(x, track.center().y() - knob / 2, knob, knob))


class LevelMeter(QWidget):
    """The last couple of seconds of audio level, newest on the right."""

    BARS = 48
    _CLIPPING = 0.98

    def __init__(self, theme: Theme):
        super().__init__()
        self._theme = theme
        self._levels = deque([0.0] * self.BARS, maxlen=self.BARS)
        self.setMinimumHeight(44)
        self.setSizePolicy(QSizePolicy.Expanding, QSizePolicy.Fixed)

    def set_theme(self, theme: Theme) -> None:
        self._theme = theme
        self.update()

    def add(self, level: float) -> None:
        self._levels.append(min(1.0, max(0.0, level)))
        self.update()

    def clear(self) -> None:
        self._levels.extend([0.0] * self.BARS)
        self.update()

    def paintEvent(self, event) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        painter.setPen(Qt.NoPen)
        step = self.width() / self.BARS
        bar = max(2.0, step * 0.55)
        for index, level in enumerate(self._levels):
            if level >= self._CLIPPING:
                color = self._theme.error
            elif level > 0.01:
                color = self._theme.accent
            else:
                color = self._theme.border
            # Square root: ordinary speech peaks around 0.1-0.3 of full
            # scale and would barely move a linear bar.
            height = max(bar, level**0.5 * self.height())
            painter.setBrush(QColor(color))
            painter.drawRoundedRect(
                QRectF(index * step, (self.height() - height) / 2, bar, height), bar / 2, bar / 2
            )
