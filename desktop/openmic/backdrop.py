"""The artwork behind the window, slightly blurred."""

from pathlib import Path

import numpy as np
from PySide6.QtCore import Qt
from PySide6.QtGui import QImage, QPixmap

# Blurring at a fixed size makes it look the same for any picture, and hides
# the enlargement of small ones.
_HEIGHT = 480
_SIGMA = 1.8


def load_backdrop(path: Path) -> QPixmap:
    """The blurred picture; a null pixmap if it can't be read."""
    image = QImage(str(path))
    if image.isNull():
        return QPixmap()
    image = image.scaledToHeight(_HEIGHT, Qt.SmoothTransformation)
    image = image.convertToFormat(QImage.Format_RGBX8888)
    width, height = image.width(), image.height()
    pixels = np.frombuffer(image.constBits(), np.uint8).reshape(height, width, 4)

    radius = round(3 * _SIGMA)
    kernel = np.exp(-0.5 * (np.arange(-radius, radius + 1) / _SIGMA) ** 2)
    kernel /= kernel.sum()
    blurred = pixels.astype(np.float32)
    for axis in (0, 1):
        margin = [(0, 0)] * 3
        margin[axis] = (radius, radius)
        padded = np.pad(blurred, margin, mode="edge")
        length = blurred.shape[axis]
        blurred = sum(
            weight * padded.take(range(offset, offset + length), axis=axis)
            for offset, weight in enumerate(kernel)
        )
    data = blurred.round().astype(np.uint8).tobytes()
    result = QImage(data, width, height, width * 4, QImage.Format_RGBX8888)
    return QPixmap.fromImage(result.copy())
