//! How full the headphones are. Windows learns it from the hands-free part of a Bluetooth headset and keeps
//! it with that device; only headsets that report it there have a number.
use windows::{
    core::{w, GUID, PCWSTR},
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::{DEVPKEY_Device_ContainerId, DEVPKEY_Device_FriendlyName}},
        Foundation::DEVPROPKEY,
    },
};

/// Not in Microsoft's headers, but it is where Windows' own Settings page gets the number.
const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };

fn read(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let (mut kind, mut buf, mut n) = (Default::default(), [0u8; 512], 512u32);
    let r = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buf.as_mut_ptr()), &mut n, 0) };
    (r == CR_SUCCESS).then(|| buf[..n as usize].to_vec())
}

fn container(b: &[u8]) -> Option<GUID> {
    let b: [u8; 16] = b.try_into().ok()?;
    Some(GUID { data1: u32::from_le_bytes(b[..4].try_into().ok()?), data2: u16::from_le_bytes([b[4], b[5]]), data3: u16::from_le_bytes([b[6], b[7]]), data4: b[8..].try_into().ok()? })
}

/// Percent left in the headphones that sound now goes to. `device` is what Windows files them under.
pub fn battery(device: Option<GUID>, output: &str) -> Option<u8> {
    [w!("BTHENUM"), w!("BTHLE")].into_iter().flat_map(nodes).filter_map(|n| {
        let same = match (device, read(n, &DEVPKEY_Device_ContainerId).and_then(|b| container(&b))) {
            (Some(a), Some(b)) if a == b => true,
            _ => {
                let name = read(n, &DEVPKEY_Device_FriendlyName)?;
                let name: Vec<u16> = name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                named(output, &String::from_utf16_lossy(&name))
            }
        };
        let left = *read(n, &BATTERY).filter(|_| same)?.first()?;
        (left <= 100).then_some(left)
    }).next()
}

/// "Tai nghe (WH-1000XM4)" is the loudspeaker of "WH-1000XM4 Hands-Free AG".
fn named(output: &str, node: &str) -> bool {
    let inside = output.rsplit_once('(').map_or(output, |x| x.1).trim_end_matches(')').trim();
    let inside = inside.strip_suffix(" Stereo").unwrap_or(inside);
    inside.chars().count() > 2 && node.strip_prefix(inside).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// Bluetooth devices that are here now.
fn nodes(kind: PCWSTR) -> Vec<u32> {
    let how = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, kind, how) != CR_SUCCESS || len < 2 {
            return vec![];
        }
        let mut ids = vec![0u16; len as usize + 256];
        if CM_Get_Device_ID_ListW(kind, &mut ids, how) != CR_SUCCESS {
            return vec![];
        }
        ids.split(|c| *c == 0).filter(|s| !s.is_empty()).filter_map(|s| {
            let id: Vec<u16> = s.iter().copied().chain([0]).collect();
            let mut n = 0;
            (CM_Locate_DevNodeW(&mut n, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS).then_some(n)
        }).collect()
    }
}

/// When to look: often just after the output changes, because a headset takes a moment to say, then rarely.
#[derive(Default)]
pub struct Watch {
    of: String,
    ticks: u32,
    found: bool,
    warned: bool,
    /// The first output is the one Vòm started with, which is no news.
    pub started: bool,
}

pub enum News {
    Level(Option<u8>),
    /// Worth a message: just connected, or running low.
    Connected(u8),
    Low(u8),
}

impl Watch {
    /// Called every half second.
    pub fn step(&mut self, device: Option<GUID>, output: &str) -> Option<News> {
        if self.of != output {
            *self = Watch { of: output.into(), started: !self.of.is_empty(), ..Default::default() };
            return Some(News::Level(None));
        }
        self.ticks += 1;
        // The number Windows still has from last time is replaced within a few seconds.
        if !matches!(self.ticks, 8 | 16 | 30 | 60) && self.ticks % if self.found { 60 } else { 600 } != 0 {
            return None;
        }
        let left = battery(device, output);
        let first = left.is_some() && !std::mem::replace(&mut self.found, left.is_some());
        self.warned &= left.is_some_and(|b| b <= 20);
        match left {
            Some(b) if b <= 15 && !self.warned => { self.warned = true; Some(News::Low(b)) }
            Some(b) if first && self.started => Some(News::Connected(b)),
            b => Some(News::Level(b)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::named;
    #[test]
    fn names() {
        assert!(named("Tai nghe (WH-1000XM4 Stereo)", "WH-1000XM4 Hands-Free AG"));
        assert!(named("Headphones (Buds2)", "Buds2"));
        assert!(!named("Loa (Realtek(R) Audio)", "WH-1000XM4"));
        assert!(!named("Headphones (Buds2)", "Buds2Pro Hands-Free AG"));
        assert!(!named("", "x"));
    }
}
