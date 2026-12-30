"""Freeze the Windows WPD transport and the shared Z 7II USB scheduler."""

import argparse
from pathlib import Path
from tempfile import TemporaryDirectory

from PyInstaller.__main__ import run

# Resolve the system typelibs before freezing, so PyInstaller can include the
# generated COM bindings even when the user has no Python installation.
import z72_wpd


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    output = parser.parse_args().output.resolve()
    entry = Path(__file__).with_name('z72_module_usb.py').resolve()
    with TemporaryDirectory(prefix='ztools-usb-') as temp:
        run([
            str(entry), '--name', 'ztools-usb', '--onefile', '--noupx', '--noconfirm',
            '--distpath', str(output), '--workpath', temp, '--specpath', temp,
            '--hidden-import', z72_wpd.API.__name__, '--hidden-import', z72_wpd.TYPES.__name__,
        ])


if __name__ == '__main__':
    main()
