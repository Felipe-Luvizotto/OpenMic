"""Picks how this operating system gets its virtual microphone."""

import sys
from typing import Callable, Optional

from .cable import DOWNLOAD_URL, CableMic, CableMissingError, CableOutput
from .pulse_output import PulseOutput
from .virtual_mic import SINK_NAME, VirtualMic, VirtualMicError

__all__ = [
    "DOWNLOAD_URL",
    "CableMissingError",
    "VirtualMicError",
    "create_output",
    "create_virtual_mic",
]

IS_LINUX = sys.platform.startswith("linux")


def create_virtual_mic():
    return VirtualMic() if IS_LINUX else CableMic()


def create_output(
    sample_rate: int,
    render: Callable[[int], bytes],
    on_error: Optional[Callable[[str], None]] = None,
):
    if IS_LINUX:
        return PulseOutput(SINK_NAME, sample_rate, render, on_error)
    return CableOutput(sample_rate, render, on_error)
