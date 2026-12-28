use super::Card;
use core_foundation::{
    base::{CFAllocatorRef, CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
    url::{CFURL, CFURLRef},
};
use std::{
    ffi::{CStr, c_char, c_int},
    mem::size_of_val,
    path::Path,
    ptr, slice,
};

#[link(name = "DiskArbitration", kind = "framework")]
unsafe extern "C" {
    fn DASessionCreate(allocator: CFAllocatorRef) -> CFTypeRef;
    fn DADiskCreateFromVolumePath(
        allocator: CFAllocatorRef,
        session: CFTypeRef,
        url: CFURLRef,
    ) -> CFTypeRef;
    fn DADiskCopyDescription(disk: CFTypeRef) -> CFDictionaryRef;
    fn DADiskCopyIOMedia(disk: CFTypeRef) -> libc::mach_port_t;
    static kDADiskDescriptionDeviceInternalKey: CFStringRef;
    static kDADiskDescriptionMediaRemovableKey: CFStringRef;
    static kDADiskDescriptionMediaEjectableKey: CFStringRef;
    static kDADiskDescriptionVolumePathKey: CFStringRef;
    static kDADiskDescriptionVolumeKindKey: CFStringRef;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IORegistryEntryGetRegistryEntryID(media: libc::mach_port_t, id: *mut u64) -> c_int;
    fn IOObjectRelease(media: libc::mach_port_t) -> c_int;
}

fn mounts() -> Vec<libc::statfs> {
    // Use a caller-owned buffer since card scans and writes can run concurrently.
    let count = unsafe { libc::getfsstat(ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count <= 0 {
        return Vec::new();
    }
    let mut volumes: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; count as usize + 8];
    let Ok(bytes) = c_int::try_from(size_of_val(volumes.as_slice())) else {
        return Vec::new();
    };
    let copied = unsafe { libc::getfsstat(volumes.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    volumes.truncate(copied.max(0) as usize);
    volumes
}

fn mount_string(value: &[c_char]) -> Option<&CStr> {
    // The fixed-size statfs text arrays contain bytes in C string format.
    let bytes = unsafe { slice::from_raw_parts(value.as_ptr().cast(), value.len()) };
    CStr::from_bytes_until_nul(bytes).ok()
}

fn external_media(session: &CFType, root: &Path, mount_kind: &[u8]) -> Option<(u64, &'static str)> {
    let url = CFURL::from_path(root, true)?;
    let disk = unsafe {
        DADiskCreateFromVolumePath(
            ptr::null(),
            session.as_CFTypeRef(),
            url.as_concrete_TypeRef(),
        )
    };
    if disk.is_null() {
        return None;
    }
    let disk = unsafe { CFType::wrap_under_create_rule(disk) };
    let description = unsafe { DADiskCopyDescription(disk.as_CFTypeRef()) };
    if description.is_null() {
        return None;
    }
    let description =
        unsafe { CFDictionary::<CFString, CFType>::wrap_under_create_rule(description) };
    let property = |key| {
        let key = unsafe { CFString::wrap_under_get_rule(key) };
        description.find(&key).map(|value| value.clone())
    };
    let flag = |key| property(key)?.downcast_into::<CFBoolean>().map(bool::from);
    let external = unsafe {
        flag(kDADiskDescriptionMediaRemovableKey) == Some(true)
            || flag(kDADiskDescriptionMediaEjectableKey) == Some(true)
            || flag(kDADiskDescriptionDeviceInternalKey) == Some(false)
    };
    if !external {
        return None;
    }
    let volume = property(unsafe { kDADiskDescriptionVolumePathKey })?.downcast_into::<CFURL>()?;
    if volume.to_path()?.as_path() != root {
        return None;
    }
    let file_system = match mount_kind {
        b"msdos" => "FAT",
        b"exfat" => "EXFAT",
        // A user-space mount may expose the driver name instead of the volume's format.
        _ => match property(unsafe { kDADiskDescriptionVolumeKindKey })?
            .downcast_into::<CFString>()?
            .to_string()
            .as_str()
        {
            "msdos" => "FAT",
            "exfat" => "EXFAT",
            _ => return None,
        },
    };

    // A disk number and mount path can both be reused after a card swap.
    let media = unsafe { DADiskCopyIOMedia(disk.as_CFTypeRef()) };
    if media == 0 {
        return None;
    }
    let mut id = 0;
    let result = unsafe { IORegistryEntryGetRegistryEntryID(media, &mut id) };
    unsafe { IOObjectRelease(media) };
    (result == 0).then_some((id, file_system))
}

fn card(session: &CFType, mount: &libc::statfs) -> Option<Card> {
    if mount.f_flags & libc::MNT_LOCAL as u32 == 0 || mount.f_flags & libc::MNT_RDONLY as u32 != 0 {
        return None;
    }
    let mount_kind = mount_string(&mount.f_fstypename)?.to_bytes();
    match mount_kind {
        b"msdos" | b"exfat" | b"lifs" | b"fskit" => {}
        _ => return None,
    }
    let root = mount_string(&mount.f_mntonname)?.to_str().ok()?;
    let label = Path::new(root).file_name()?.to_str()?;
    let (id, file_system) = external_media(session, Path::new(root), mount_kind)?;
    let block_size = u64::from(mount.f_bsize);
    Some(Card::read_volume(
        format!("{id:016X}:{root}"),
        format!("{}/", root.trim_end_matches('/')),
        label.to_owned(),
        file_system.to_owned(),
        mount.f_blocks.saturating_mul(block_size),
        mount.f_bavail.saturating_mul(block_size),
    ))
}

pub fn mounted_cards() -> Vec<Card> {
    let session = unsafe { DASessionCreate(ptr::null()) };
    if session.is_null() {
        return Vec::new();
    }
    let session = unsafe { CFType::wrap_under_create_rule(session) };
    mounts()
        .iter()
        .filter_map(|mount| card(&session, mount))
        .collect()
}
