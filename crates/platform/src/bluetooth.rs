//! Connecting and disconnecting a paired Bluetooth device.
//! `core/bluetooth.rs` says which of the two there is for which device.
use crate::net::Bluetooth;
use crate::util::take;
use std::collections::HashSet;
use windows::core::*;
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_ContainerId;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToGUID;
use windows::Win32::System::Com::*;
use windows::Win32::System::IO::DeviceIoControl;

/// Everything built into the computer shares this container, its own speakers too.
const COMPUTER: GUID = GUID::from_u128(0x00000000_0000_0000_ffff_ffffffffffff);
/// Of `bthioctl.h`, which the `windows` crate leaves out.
const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41000c;

/// Windows puts whatever belongs to one device into one container: its links, its outputs, its microphones.
pub fn container(id: GUID) -> Option<GUID> {
    (id != GUID::zeroed() && id != COMPUTER).then_some(id)
}

/// All outputs and microphones, also of devices that are away.
fn endpoints() -> Result<(IMMDeviceEnumerator, Vec<(GUID, IMMDevice)>)> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        let key = PROPERTYKEY { fmtid: DEVPKEY_Device_ContainerId.fmtid, pid: DEVPKEY_Device_ContainerId.pid };
        let id = |d: &IMMDevice| container(PropVariantToGUID(&d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&key).ok()?).ok()?);
        let list = (0..all.GetCount()?).filter_map(|i| all.Item(i).ok()).filter_map(|d| Some((id(&d)?, d))).collect();
        Ok((e, list))
    }
}

/// The containers with sound, and whether it is there right now. One that is disabled in Windows says nothing about that.
pub fn sounds() -> Vec<(GUID, bool)> {
    let Ok((_, list)) = endpoints() else { return vec![] };
    list.into_iter()
        .filter_map(|(id, d)| match unsafe { d.GetState() }.ok()? {
            DEVICE_STATE_ACTIVE => Some((id, true)),
            DEVICE_STATE_UNPLUGGED => Some((id, false)),
            _ => None,
        })
        .collect()
}

/// `false` when nobody took the request. `true` only means that it is being tried. This can take seconds.
pub fn switch(d: &Bluetooth, on: bool) -> bool {
    let asked = d.links.sound.is_some() && d.container.is_some_and(|c| ask(c, on).unwrap_or(false));
    asked || (!on && d.links.classic && smooth_core::bluetooth::address(&d.id).is_some_and(cut))
}

/// Music and calls have a driver each, and both have to be asked.
fn ask(of: GUID, on: bool) -> Result<bool> {
    let property = if on { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
    let request = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: KSPROPSETID_BtAudio, Id: property.0 as u32, Flags: KSPROPERTY_TYPE_GET } } };
    let (e, list) = endpoints()?;
    let mut asked = HashSet::new();
    let mut taken = false;
    for (_, d) in list.iter().filter(|(id, _)| *id == of) {
        // An endpoint has a single connector, and the driver is at the other end of it.
        let driver = || unsafe { d.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetDeviceIdConnectedTo().map(take) };
        let Ok(id) = driver() else { continue };
        // The output and the microphone for calls share one.
        if !asked.insert(id.clone()) {
            continue;
        }
        let send = || unsafe {
            let c: IKsControl = e.GetDevice(&HSTRING::from(&id))?.Activate(CLSCTX_ALL, None)?;
            c.KsProperty(&request, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut 0)
        };
        taken |= send().is_ok();
    }
    Ok(taken)
}

/// Cut a classic link at whichever radio has it. The device stays paired.
fn cut(address: u64) -> bool {
    unsafe {
        let mut radio = HANDLE::default();
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let Ok(find) = BluetoothFindFirstRadio(&p, &mut radio) else { return false };
        let mut done = false;
        loop {
            done |= DeviceIoControl(radio, IOCTL_BTH_DISCONNECT_DEVICE, Some((&raw const address).cast()), size_of::<u64>() as u32, None, 0, Some(&mut 0), None).is_ok();
            let _ = CloseHandle(radio);
            if done || BluetoothFindNextRadio(find, &mut radio).is_err() {
                break;
            }
        }
        let _ = BluetoothFindRadioClose(find);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speakers_of_the_computer_belong_to_no_device() {
        assert_eq!(container(COMPUTER), None);
        assert_eq!(container(GUID::zeroed()), None);
        let id = GUID::from_u128(7);
        assert_eq!(container(id), Some(id));
    }
}
