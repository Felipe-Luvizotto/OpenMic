"""Which of this machine's IPv4 addresses the phone should be pointed at."""

import re
import socket
import subprocess
import sys

_IP_ADDR_LINE = re.compile(r"^\d+:\s+(\S+)\s+inet\s+(\d+\.\d+\.\d+\.\d+)")

# Virtual interfaces created by container/VM tooling never reach the phone —
# they're isolated bridge networks local to this machine (Docker, Podman,
# libvirt, VPNs). Surfacing one of these as the "use this" IP produces an
# address the phone can never connect to.
VIRTUAL_IFACE_PREFIXES = ("docker", "br-", "veth", "virbr", "vmnet", "podman", "tun", "tap")


# The same on Windows and macOS, where adapters have descriptive names.
VIRTUAL_ADAPTER_WORDS = (
    "virtual", "vmware", "hyper-v", "vethernet", "wsl", "docker", "tap-", "wireguard",
    "tailscale", "zerotier", "bluetooth", "utun", "bridge",
)


def is_virtual_iface(name: str) -> bool:
    return name.startswith(VIRTUAL_IFACE_PREFIXES)


def _default_route_ip() -> str:
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
            probe.connect(("8.8.8.8", 80))  # UDP: nothing is actually sent
            return probe.getsockname()[0]
    except OSError:
        return "127.0.0.1"


def _adapter_ips() -> list[str]:
    """Addresses on Windows/macOS: the one in use for the internet first."""
    import ifaddr  # comes with zeroconf

    addresses = []
    for adapter in ifaddr.get_adapters():
        if any(word in adapter.nice_name.lower() for word in VIRTUAL_ADAPTER_WORDS):
            continue
        addresses += [ip.ip for ip in adapter.ips if ip.is_IPv4]
    addresses = sorted(ip for ip in addresses if not ip.startswith(("127.", "169.254.")))
    default = _default_route_ip()
    if default in addresses or not addresses:
        addresses = [default] + [ip for ip in addresses if ip != default]
    return addresses


def get_local_ips() -> list[str]:
    """Local IPv4 addresses, WiFi interfaces first.

    Picking "whichever interface handles outbound internet traffic" doesn't
    work here: this machine's default route can go over a wired/USB interface
    while the phone is only reachable over WiFi. Interface *names* are a much
    more reliable signal than routing — Linux's predictable naming scheme
    prefixes wireless interfaces with "wl" (wlp1s0, wlan0, ...), unlike wired/
    USB-ethernet ("en...") or other interfaces.
    """
    if not sys.platform.startswith("linux"):
        return _adapter_ips()

    by_iface: dict[str, str] = {}
    try:
        result = subprocess.run(
            ["ip", "-4", "-o", "addr", "show"],
            capture_output=True,
            text=True,
            timeout=2,
        )
        for line in result.stdout.splitlines():
            match = _IP_ADDR_LINE.match(line)
            if match:
                iface, ip = match.groups()
                if ip.startswith("127.") or is_virtual_iface(iface):
                    continue
                by_iface[iface] = ip
    except (OSError, subprocess.SubprocessError):
        pass

    if not by_iface:
        return [_default_route_ip()]

    wifi_ips = sorted(ip for iface, ip in by_iface.items() if iface.startswith("wl"))
    other_ips = sorted(ip for iface, ip in by_iface.items() if not iface.startswith("wl"))
    return wifi_ips + other_ips or ["127.0.0.1"]
