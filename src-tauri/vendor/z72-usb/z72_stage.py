"""Upload a pair of Z 7II modules and verify the copy on the camera."""

from binascii import crc32
import secrets
import struct

from usb_scheduler import progress


STAGE_CONTROL, STAGE_PUT = 0x94E4, 0x94E5
STAGE_STATUS, STAGE_BEGIN, STAGE_VERIFY, STAGE_ABORT = range(4)
STAGE_IDLE, STAGE_WRITING, STAGE_READING, STAGE_STAGED = range(4)
STAGE_REPLY = struct.Struct('<4s7I')
STAGE_CHUNK = 65536


def stage_status(camera, action=STAGE_STATUS, *params):
    data = camera.request(STAGE_CONTROL, (action, *params), data_in=True)
    if len(data) != STAGE_REPLY.size:
        raise RuntimeError('USB module staging returned an incomplete status.')
    magic, version, phase, stage_id, size, offset, checksum, drive = STAGE_REPLY.unpack(data)
    if magic != b'Z72P' or version != 1 or phase > STAGE_STAGED or offset > size or drive not in (0, 65, 66):
        raise RuntimeError('Unexpected USB module staging status.')
    return phase, stage_id, size, offset, checksum, drive


def pair_bundle(main_image, slave_image):
    if any(not 128 <= len(image) <= 4 << 20 for image in (main_image, slave_image)):
        raise RuntimeError('Each image must fit the camera’s 4 MiB USB transfer limit.')
    return struct.pack('<4sIII', b'Z72P', 1, len(main_image), len(slave_image)) + main_image + slave_image


def stage_bundle(camera, bundle, drive):
    checksum = crc32(bundle)
    stage_id = secrets.randbelow(0xFFFFFFFE) + 1
    slot = int(drive == 'B')
    intended = f'{drive}:\\Z72DEV\\{stage_id:08X}.PAK'

    try:
        state = stage_status(camera)
    except RuntimeError as error:
        if str(error) == 'PTP 0x94E4 returned 0x2005.':
            raise RuntimeError('Turn on Developer mode at the bottom of the camera Setup Menu before uploading.') from error
        raise
    if state[0] not in (STAGE_IDLE, STAGE_STAGED):
        raise RuntimeError('A module transfer is already in progress.')

    begun = False
    try:
        progress(f'upload {stage_id:08X}')
        state = stage_status(camera, STAGE_BEGIN, slot, stage_id, len(bundle), checksum)
        begun = True
        if state != (STAGE_WRITING, stage_id, len(bundle), 0, 0, ord(drive)):
            raise RuntimeError('The camera did not open the requested staging file.')
        for offset in range(0, len(bundle), STAGE_CHUNK):
            chunk = bundle[offset:offset + STAGE_CHUNK]
            camera.request(STAGE_PUT, (offset, len(chunk)), data_in=False, data_out=chunk)
        progress(f'verify {stage_id:08X}')
        for offset in range(0, len(bundle), STAGE_CHUNK):
            phase, received_id, size, checked, actual_crc, read_drive = stage_status(camera, STAGE_VERIFY)
            expected = min(offset + STAGE_CHUNK, len(bundle))
            if ((received_id, size, checked, read_drive) != (stage_id, len(bundle), expected, ord(drive))
                    or phase != (STAGE_STAGED if expected == len(bundle) else STAGE_READING)):
                raise RuntimeError('Camera read-back progress does not match the staged package.')
        if actual_crc != checksum:
            raise RuntimeError('The staged package did not pass camera read-back verification.')
    except (RuntimeError, OSError) as error:
        if begun and camera.synchronized:
            try:
                stage_status(camera, STAGE_ABORT)
            except (RuntimeError, OSError) as cleanup:
                error.add_note(f'Could not close the interrupted transfer: {cleanup}')
        raise RuntimeError(f'USB module staging did not confirm {intended}. {error}') from error
    return {'staged_path': intended, 'package_id': f'{stage_id:08X}', 'bytes': len(bundle),
            'crc32': f'{checksum:08x}'}
