"""Advertises the desktop server on the local network via mDNS so the phone
app can find it without the user typing an IP address."""

import logging
import socket
from concurrent.futures import ThreadPoolExecutor
from typing import Optional

from zeroconf import ServiceInfo, Zeroconf

SERVICE_TYPE = "_openmic._udp.local."

_log = logging.getLogger(__name__)


class ServiceAdvertiser:
    """Registering and unregistering wait on the network for up to a couple
    of seconds, so both run on a worker thread, in the order requested."""

    def __init__(self):
        self._worker = ThreadPoolExecutor(max_workers=1, thread_name_prefix="openmic-mdns")
        self._zeroconf: Optional[Zeroconf] = None
        self._info: Optional[ServiceInfo] = None

    def start(self, port: int, ip: str) -> None:
        """Advertise this address, replacing any previous one."""
        self._worker.submit(self._guarded, self._register, port, ip)

    def stop(self) -> None:
        self._worker.submit(self._guarded, self._unregister)

    def close(self) -> None:
        """Withdraw the advertisement and wait until that is done."""
        self.stop()
        self._worker.shutdown(wait=True)

    @staticmethod
    def _guarded(action, *args) -> None:
        try:
            action(*args)
        except Exception as exc:  # noqa: BLE001
            # Discovery is a convenience: typing the IP still works.
            _log.warning("mDNS advertising failed: %s", exc)

    def _register(self, port: int, ip: str) -> None:
        self._unregister()
        hostname = socket.gethostname()
        self._info = ServiceInfo(
            SERVICE_TYPE,
            f"OpenMic on {hostname}.{SERVICE_TYPE}",
            port=port,
            parsed_addresses=[ip],
            server=f"{hostname}.local.",
        )
        self._zeroconf = Zeroconf()
        self._zeroconf.register_service(self._info, allow_name_change=True)

    def _unregister(self) -> None:
        zeroconf, info = self._zeroconf, self._info
        self._zeroconf = None
        self._info = None
        if zeroconf is not None:
            try:
                if info is not None:
                    zeroconf.unregister_service(info)
            finally:
                zeroconf.close()
