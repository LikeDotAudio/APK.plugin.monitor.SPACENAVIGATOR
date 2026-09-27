// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The kernel's side of the puck: event nodes, what they say they are, and the
//! `input_event` records they hand back.
//!
//! Owns: the wire constants of `linux/input.h` and `linux/input-event-codes.h`
//! (the only literals here, and they are the kernel's, not ours), decoding a
//! read buffer into events, and asking an OPEN node what it is.
//!
//! WHY IDENTIFICATION IS BY CAPABILITY AND NOT BY NAME
//!
//! The Python probe matched `046d` and a table of seven product ids. A table of
//! the things being discovered is a table that is wrong the day somebody plugs
//! in the eighth, and the property that makes a node a puck is not who made it
//! — it is that the kernel says it carries six axes (translate x/y/z, rotate
//! rx/ry/rz: codes 0..5) and buttons in the BTN_MISC range. A mouse has two
//! relative axes and a wheel; a gamepad's buttons are BTN_GAMEPAD, not
//! BTN_MISC; a SpaceNavigator is `EV=20017`, `REL=3f`, `KEY=3 0 0 0 0` (BTN_0,
//! BTN_1). So the node is asked, with EVIOCGBIT, and answers for itself.
//!
//! WHY THE OPEN DESCRIPTOR AND NOT SYSFS
//!
//! Input devices are not namespaced: a container sees the host's whole
//! /sys/class/input while its /dev/input holds only the nodes handed to it one
//! at a time. The old sysfs walk derived `event9` from host numbering inside a
//! container whose puck was `event0`. Asking the descriptor answers about a
//! device this process can really read, in this namespace.

use std::ffi::CString;
use std::os::fd::RawFd;

// ---------------------------------------------------- linux/input-event-codes.h
pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
/// This puck reports on EV_REL; some of the family on EV_ABS. Both are read,
/// because which one a unit emits is a kernel-version question. The bench
/// SpaceNavigator has NO EV_ABS bit at all — a filter reading EV_ABS alone
/// observes nothing on it (PLAN-368.01, `check-confirm-sense.py`'s finding).
pub const EV_REL: u16 = 0x02;
pub const EV_ABS: u16 = 0x03;
/// Axis codes 0..5 are X, Y, Z, RX, RY, RZ on both REL and ABS.
pub const AXIS_CODES: u16 = 6;
/// BTN_MISC, a.k.a. BTN_0 — the puck's first button; BTN_1 is the next.
pub const BTN_0: u16 = 0x100;
/// The last code of the BTN_MISC block (BTN_9). A puck's buttons live here.
pub const BTN_MISC_LAST: u16 = 0x109;
pub const KEY_MAX: usize = 0x2ff;
pub const REL_MAX: usize = 0x0f;
pub const ABS_MAX: usize = 0x3f;
pub const EV_MAX: usize = 0x1f;

// ---------------------------------------------------------------- linux/input.h
const IOC_READ: u64 = 2;
const IOC_WRITE: u64 = 1;
const EVDEV_MAGIC: u64 = b'E' as u64;

const fn ioc(dir: u64, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | (EVDEV_MAGIC << 8) | nr
}

/// `struct input_id` — bustype, vendor, product, version: four `__u16`.
pub const EVIOCGID: u64 = ioc(IOC_READ, 0x02, 8);
pub const EVIOCGRAB: u64 = ioc(IOC_WRITE, 0x90, std::mem::size_of::<libc::c_int>() as u64);
pub const NAME_LEN: usize = 256;
pub const EVIOCGNAME: u64 = ioc(IOC_READ, 0x06, NAME_LEN as u64);
/// `EVIOCGBIT(ev, len)`: the capability bitmap of event type `ev` (0 = the
/// types themselves).
pub const fn eviocgbit(ev: u16, len: usize) -> u64 {
    ioc(IOC_READ, 0x20 + ev as u64, len as u64)
}

/// One `struct input_event` in the size this kernel writes — a `timeval`
/// then type, code, value. 24 bytes on 64-bit, 16 on 32-bit.
pub const EVENT_SIZE: usize = std::mem::size_of::<libc::input_event>();

/// One decoded event, the timestamp dropped: nothing here uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

/// Every whole event in `buf`. A trailing partial record is not an event.
pub fn decode(buf: &[u8]) -> Vec<Event> {
    buf.chunks_exact(EVENT_SIZE)
        .map(|chunk| {
            // SAFETY: `chunk` is exactly size_of::<input_event>() bytes, and
            // read_unaligned makes no alignment demand of it.
            let raw: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr().cast()) };
            Event {
                kind: raw.type_,
                code: raw.code,
                value: raw.value,
            }
        })
        .collect()
}

/// The bytes of one event, as the kernel would write it. For the tests and for
/// the bench tool's own round trip.
pub fn encode(kind: u16, code: u16, value: i32) -> Vec<u8> {
    let raw = libc::input_event {
        time: libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        },
        type_: kind,
        code,
        value,
    };
    // SAFETY: input_event is plain old data; viewing it as bytes is sound.
    unsafe {
        std::slice::from_raw_parts((&raw as *const libc::input_event).cast::<u8>(), EVENT_SIZE)
    }
    .to_vec()
}

/// What a node declares it can emit, as the four bitmaps that matter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub ev: Vec<u8>,
    pub rel: Vec<u8>,
    pub abs: Vec<u8>,
    pub key: Vec<u8>,
}

fn bit(map: &[u8], n: usize) -> bool {
    map.get(n / 8)
        .is_some_and(|byte| byte & (1 << (n % 8)) != 0)
}

impl Capabilities {
    /// Six axes on one of the two axis types, and at least one BTN_MISC key.
    /// That is the puck, whoever made it — see the module note.
    pub fn is_six_axis_puck(&self) -> bool {
        let six_on = |kind: u16, map: &[u8]| {
            bit(&self.ev, kind as usize) && (0..AXIS_CODES as usize).all(|code| bit(map, code))
        };
        let axes = six_on(EV_REL, &self.rel) || six_on(EV_ABS, &self.abs);
        let buttons = bit(&self.ev, EV_KEY as usize)
            && (BTN_0 as usize..=BTN_MISC_LAST as usize).any(|code| bit(&self.key, code));
        axes && buttons
    }

    /// For tests and the bench tool: a bitmap set of the given bits.
    pub fn bits(set: &[usize], max: usize) -> Vec<u8> {
        let mut map = vec![0u8; max / 8 + 1];
        for &n in set {
            map[n / 8] |= 1 << (n % 8);
        }
        map
    }
}

/// What the node says about itself: its name and its USB-shaped id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub name: String,
    pub vendor: u16,
    pub product: u16,
}

impl Identity {
    /// The `device` block on the retained status. `model` is the kernel's own
    /// name for the device: the window draws `device.model`, and there is no
    /// longer a table to look a nicer one up in.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name,
            "model": self.name,
            "vendor": format!("{:04x}", self.vendor),
            "product": format!("{:04x}", self.product),
        })
    }
}

/// An open, non-blocking, read-only event node. Closed on drop.
pub struct Node {
    pub fd: RawFd,
    pub path: String,
}

impl Node {
    pub fn open(path: &str) -> std::io::Result<Node> {
        let c = CString::new(path)
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        // SAFETY: a valid C string and constant flags.
        let fd = unsafe {
            libc::open(
                c.as_ptr(),
                libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Node {
            fd,
            path: path.to_string(),
        })
    }

    fn ioctl_read(&self, request: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        // SAFETY: `buf` is at least as long as the size encoded in `request`
        // by every caller in this file.
        let n = unsafe { libc::ioctl(self.fd, request as _, buf.as_mut_ptr()) };
        if n < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    pub fn capabilities(&self) -> std::io::Result<Capabilities> {
        let get = |ev: u16, max: usize| -> std::io::Result<Vec<u8>> {
            let mut map = vec![0u8; max / 8 + 1];
            let len = map.len();
            self.ioctl_read(eviocgbit(ev, len), &mut map)?;
            Ok(map)
        };
        Ok(Capabilities {
            ev: get(0, EV_MAX)?,
            rel: get(EV_REL, REL_MAX)?,
            abs: get(EV_ABS, ABS_MAX)?,
            key: get(EV_KEY, KEY_MAX)?,
        })
    }

    pub fn identity(&self) -> std::io::Result<Identity> {
        let mut id = [0u8; 8];
        self.ioctl_read(EVIOCGID, &mut id)?;
        let word = |i: usize| u16::from_ne_bytes([id[i * 2], id[i * 2 + 1]]);
        let mut name = vec![0u8; NAME_LEN];
        self.ioctl_read(EVIOCGNAME, &mut name)?;
        let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
        Ok(Identity {
            name: String::from_utf8_lossy(&name[..end]).to_string(),
            vendor: word(1),
            product: word(2),
        })
    }

    /// EVIOCGRAB on or off. The argument is passed BY VALUE, as the kernel
    /// reads it.
    pub fn grab(&self, on: bool) -> std::io::Result<()> {
        // SAFETY: EVIOCGRAB takes an int by value.
        let rc = unsafe { libc::ioctl(self.fd, EVIOCGRAB as _, libc::c_int::from(on)) };
        if rc < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Wait up to `timeout_ms` for something to read. True when there is, or
    /// when the node has gone (the read that follows says which).
    pub fn wait(&self, timeout_ms: i32) -> bool {
        let mut pfd = libc::pollfd {
            fd: self.fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd.
        let n = unsafe { libc::poll(&mut pfd, 1, timeout_ms.max(0)) };
        n > 0 && pfd.revents != 0
    }

    /// Every event waiting, up to `max_events` per read(2); `exhaust` keeps
    /// reading until the kernel says there is no more. `Err` is the device
    /// having gone away — an unplug, which is a normal end and not a crash.
    pub fn drain(&self, max_events: usize, exhaust: bool) -> std::io::Result<Vec<Event>> {
        let mut out = Vec::new();
        let mut buf = vec![0u8; EVENT_SIZE * max_events.max(1)];
        loop {
            // SAFETY: `buf` is valid for its whole length.
            let n = unsafe { libc::read(self.fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::WouldBlock {
                    return Ok(out);
                }
                return Err(err);
            }
            if n == 0 {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
            }
            out.extend(decode(&buf[..n as usize]));
            if !exhaust || (n as usize) < buf.len() {
                return Ok(out);
            }
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        // SAFETY: the descriptor is ours and closed exactly once.
        unsafe { libc::close(self.fd) };
    }
}

/// The first node under `dir` that says it is a six-axis puck, opened, with
/// what it said. Walked in kernel number order so the answer is repeatable.
pub fn find(dir: &str) -> Option<(Node, Identity)> {
    let mut nodes: Vec<(u32, String)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let number = name.strip_prefix("event")?.parse().ok()?;
            Some((number, entry.path().to_string_lossy().to_string()))
        })
        .collect();
    nodes.sort();
    nodes.into_iter().find_map(|(_, path)| {
        let node = Node::open(&path).ok()?;
        let caps = node.capabilities().ok()?;
        if !caps.is_six_axis_puck() {
            return None;
        }
        let identity = node.identity().ok()?;
        Some((node, identity))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bench SpaceNavigator as `/proc/bus/input/devices` shows it:
    /// EV=20017 (SYN KEY REL MSC LED), REL=3f, BTN_0 and BTN_1, NO EV_ABS.
    fn spacenavigator() -> Capabilities {
        Capabilities {
            ev: Capabilities::bits(&[0, 1, 2, 4, 0x11], EV_MAX),
            rel: Capabilities::bits(&[0, 1, 2, 3, 4, 5], REL_MAX),
            abs: Capabilities::bits(&[], ABS_MAX),
            key: Capabilities::bits(&[0x100, 0x101], KEY_MAX),
        }
    }

    #[test]
    fn the_ioctl_numbers_are_the_kernels() {
        // The values the Python probe carried, computed rather than retyped.
        assert_eq!(EVIOCGID, 0x8008_4502);
        assert_eq!(EVIOCGRAB, 0x4004_4590);
        assert_eq!(EVIOCGNAME, 0x8000_0000 | (256 << 16) | (0x45 << 8) | 0x06);
        assert_eq!(eviocgbit(EV_REL, 2), 0x8002_4522);
    }

    #[test]
    fn a_puck_is_found_by_what_it_declares() {
        assert!(spacenavigator().is_six_axis_puck());
        // The same body on EV_ABS, as some of the family report it.
        let abs = Capabilities {
            ev: Capabilities::bits(&[0, 1, 3], EV_MAX),
            rel: Capabilities::bits(&[], REL_MAX),
            abs: Capabilities::bits(&[0, 1, 2, 3, 4, 5], ABS_MAX),
            key: Capabilities::bits(&[0x100], KEY_MAX),
        };
        assert!(abs.is_six_axis_puck());
    }

    #[test]
    fn a_mouse_and_a_gamepad_are_not_pucks() {
        // REL_X, REL_Y, REL_HWHEEL, REL_WHEEL and BTN_LEFT..BTN_MIDDLE.
        let mouse = Capabilities {
            ev: Capabilities::bits(&[0, 1, 2], EV_MAX),
            rel: Capabilities::bits(&[0, 1, 6, 8], REL_MAX),
            abs: Capabilities::bits(&[], ABS_MAX),
            key: Capabilities::bits(&[0x110, 0x111, 0x112], KEY_MAX),
        };
        assert!(!mouse.is_six_axis_puck());
        // Six ABS axes, but its buttons are BTN_GAMEPAD, not BTN_MISC.
        let pad = Capabilities {
            ev: Capabilities::bits(&[0, 1, 3], EV_MAX),
            rel: Capabilities::bits(&[], REL_MAX),
            abs: Capabilities::bits(&[0, 1, 2, 3, 4, 5], ABS_MAX),
            key: Capabilities::bits(&[0x130, 0x131], KEY_MAX),
        };
        assert!(!pad.is_six_axis_puck());
        // Six axes with the type bit missing is not six axes the core delivers.
        let mut no_rel_bit = spacenavigator();
        no_rel_bit.ev = Capabilities::bits(&[0, 1], EV_MAX);
        assert!(!no_rel_bit.is_six_axis_puck());
    }

    #[test]
    fn events_decode_from_the_kernels_layout() {
        let mut buf = encode(EV_REL, 1, -175);
        buf.extend(encode(EV_KEY, BTN_0, 1));
        buf.extend(encode(EV_SYN, 0, 0));
        // A torn trailing record is dropped, not misread.
        buf.extend(&encode(EV_ABS, 3, 9)[..EVENT_SIZE / 2]);
        let events = decode(&buf);
        assert_eq!(
            events,
            vec![
                Event {
                    kind: EV_REL,
                    code: 1,
                    value: -175
                },
                Event {
                    kind: EV_KEY,
                    code: BTN_0,
                    value: 1
                },
                Event {
                    kind: EV_SYN,
                    code: 0,
                    value: 0
                },
            ]
        );
    }
}
