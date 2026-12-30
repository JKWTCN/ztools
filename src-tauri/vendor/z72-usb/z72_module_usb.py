"""Windows USB operations used by ztools for the camera's stable module pair."""

import json
from pathlib import Path
import sys
import time

from usb_scheduler import progress, usb_operation
from z72_stage import STAGE_CONTROL, STAGE_REPLY, pair_bundle, stage_bundle
from z72_wpd import Camera


STATUS, INSTALL, REMOVE, RESTART, CLEAN = range(9, 14)
LEGACY = 0xFFFFFFFF


def control(camera, action=STATUS, *params):
    try:
        reply = camera.request(STAGE_CONTROL, (action, *params), data_in=True)
    except RuntimeError as error:
        if action == STATUS and str(error) in (
            'PTP 0x94E4 returned 0x2005.', 'PTP 0x94E4 returned 0x201D.',
            'Unexpected MTP reply size 0.',
        ):
            raise RuntimeError('Enable Developer mode and install the USB module management loader.') from error
        if str(error) in ('PTP 0x94E4 returned 0x2019.', 'Unexpected MTP reply size 0.'):
            raise RuntimeError('The camera did not confirm the request. Check its module status before retrying.') from error
        raise
    if len(reply) != STAGE_REPLY.size:
        raise RuntimeError('Incomplete USB module management status.')
    magic, version, drive, configured, booted, queued, trial, flags = STAGE_REPLY.unpack(reply)
    if (magic, version) != (b'Z72R', 1) or drive not in (65, 66) or queued > 1 or flags & ~15:
        raise RuntimeError('Unexpected USB module management protocol response.')
    return {
        'device': camera.id, 'card': chr(drive), 'configured': configured, 'booted': booted,
        'trialBusy': bool(queued or trial), 'mainReady': bool(flags & 1), 'slaveReady': bool(flags & 2),
        'cleanupPending': bool(flags & 4), 'installed': bool(configured and (configured != LEGACY or flags & 8)),
    }


def same_target(current, target, configured):
    if (current['device'], current['card'], current['configured']) != (
        target['device'], target['card'], configured,
    ):
        raise RuntimeError('The camera, startup card or installed package changed. Refresh module status.')
    if current['trialBusy']:
        raise RuntimeError('A development trial is queued or running. Return to the stable modules first.')


def ready(current):
    if current['booted'] != current['configured']:
        return False
    if current['configured'] == 0:
        return not (current['mainReady'] or current['slaveReady'])
    return current['mainReady'] and current['slaveReady']


def wait_ready(target, configured):
    deadline = time.monotonic() + 90
    last = ''
    while time.monotonic() < deadline:
        try:
            with Camera() as camera:
                current = control(camera)
                same_target(current, target, configured)
                if ready(current):
                    if current['cleanupPending']:
                        progress('clean up previous stable modules')
                        current = control(camera, CLEAN, configured)
                        same_target(current, target, configured)
                    if current['cleanupPending'] or not ready(current):
                        raise RuntimeError('The camera did not confirm cleanup and startup.')
                    return current
                last = f'main ready={current["mainReady"]}, slave ready={current["slaveReady"]}'
        except (OSError, RuntimeError) as error:
            # An empty WPD device list is normal while the camera restarts.
            if str(error) != 'Expected one Z 7II connected to Windows in MTP/PTP mode.' and not str(error).startswith('Windows MTP'):
                raise
            last = str(error)
        time.sleep(0.75)
    raise RuntimeError(f'Timed out verifying the camera after restart. {last}')


def manage(action, target=None, main=None, slave=None):
    bundle = pair_bundle(Path(main).read_bytes(), Path(slave).read_bytes()) if action == 'install' else None
    with usb_operation(f'ztools USB modules {action}'):
        with Camera() as camera:
            current = control(camera)
            if action == 'status':
                return current
            configured = target['configured']
            same_target(current, target, configured)
            if action != 'finish' and current['booted'] != configured:
                raise RuntimeError('A saved module change is waiting for restart. Finish it first.')
            if current['cleanupPending'] and ready(current):
                current = control(camera, CLEAN, configured)
                same_target(current, target, configured)
            if action == 'install':
                if current['cleanupPending']:
                    raise RuntimeError('Previous modules are still on the card. Finish the pending change first.')
                upload = stage_bundle(camera, bundle, current['card'])
                next_id = int(upload['package_id'], 16)
                current = control(camera, INSTALL, configured, next_id)
                configured = next_id
            elif action == 'uninstall' and current['installed']:
                current = control(camera, REMOVE, configured)
                configured = 0
            same_target(current, target, configured)
            restarting = current['booted'] != configured
            if restarting:
                progress('restart camera')
                acknowledged = control(camera, RESTART, configured)
                same_target(acknowledged, target, configured)
            elif ready(current) or (action == 'uninstall' and not current['installed']):
                return current
            else:
                raise RuntimeError('The selected module pair did not start on both E6 processors.')
        progress('verify camera after restart')
        return wait_ready(target, configured)


def main():
    try:
        request = json.load(sys.stdin.buffer)
        action = request['action']
        if action not in ('status', 'install', 'uninstall', 'finish'):
            raise ValueError('Unknown USB module operation.')
        result = manage(action, request.get('target'), request.get('main'), request.get('slave'))
        reply = {'status': result}
    except (OSError, RuntimeError, ValueError, KeyError) as error:
        reply = {'error': str(error)}
    print(json.dumps(reply))


if __name__ == '__main__':
    main()
