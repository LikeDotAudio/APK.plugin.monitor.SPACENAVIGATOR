// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! One reader per event node — the guard that catches what the subject check
//! cannot, taken BEFORE the broker is touched.
//!
//! The client id is derived from the node, which separates two probes on two
//! nodes and CANNOT separate two on ONE: each reads its own id back off the
//! retained status and concludes it is looking at itself restarting. The
//! eviction counter stops them after the fact, with the flap already on the
//! wire. Measured 2026-09-07: two of six processes held one id between them,
//! 22 CONNACKs and 31 status transitions in thirty seconds. PLAN-854.01.
//!
//! EVIOCGRAB IS NOT THE ANSWER: a grab must stay opt-in (it hides the puck
//! from the desktop), it is applied after the broker connection, and its EBUSY
//! names nobody. So the claim is a FILE named for the node, `flock`ed, holding
//! the holder's pid — no device semantics, cannot go stale (the kernel drops
//! it when the holder dies, however it dies), and the refusal names who has
//! it. Failing to open a lock at all is a warning, not a refusal: a bench with
//! no writable lock directory degrades to the behaviour it had before.
//!
//! PER MOUNT NAMESPACE, and that is the right scope: a container and its host
//! see one puck under two node names, derive two ids, and the subject check
//! already refuses the second. This is for same namespace, same node, same id.

use std::ffi::CString;
use std::os::fd::RawFd;

/// A held claim. Dropping it closes the descriptor, which releases the flock.
/// The file is left behind on purpose: unlinking it would race a probe that
/// has already opened it and is about to lock.
#[derive(Debug)]
pub struct NodeLock {
    fd: RawFd,
    pub path: String,
}

impl Drop for NodeLock {
    fn drop(&mut self) {
        // SAFETY: our descriptor, closed exactly once.
        unsafe { libc::close(self.fd) };
    }
}

/// Who already holds the node, as the refusal will name them.
#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub path: String,
    pub holder: String,
}

/// Where the claim on `node` lives: `apk-spacenavigator-<node>.lock` in the
/// first writable directory of `dirs`. World-writable and cleared at boot,
/// because the two probes may belong to two users — never XDG_RUNTIME_DIR,
/// which is 0700 per user and would let every cross-user pair through.
pub fn path_for(node: &str, dirs: &[String]) -> Option<String> {
    let mut tag = String::new();
    for c in node.chars() {
        if c.is_ascii_alphanumeric() {
            tag.push(c);
        } else if !tag.ends_with('-') {
            tag.push('-');
        }
    }
    let tag = tag.trim_matches('-');
    let tag = if tag.is_empty() { "nonode" } else { tag };
    let writable = |dir: &str| {
        let Ok(c) = CString::new(dir) else {
            return false;
        };
        // SAFETY: a valid C string.
        std::path::Path::new(dir).is_dir() && unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0
    };
    dirs.iter().find(|d| writable(d)).map(|dir| {
        format!(
            "{}/apk-spacenavigator-{tag}.lock",
            dir.trim_end_matches('/')
        )
    })
}

fn open(path: &str, flags: libc::c_int) -> Option<RawFd> {
    let c = CString::new(path).ok()?;
    // SAFETY: a valid C string; mode applies only with O_CREAT.
    let fd = unsafe { libc::open(c.as_ptr(), flags | libc::O_CLOEXEC, 0o666 as libc::c_uint) };
    (fd >= 0).then_some(fd)
}

/// Take the claim. `Ok(Some)` holds it, `Ok(None)` is "no lock could be
/// opened — carry on unguarded" (said by the caller), `Err` is another process
/// holding this node.
pub fn take(path: &str) -> Result<Option<NodeLock>, Taken> {
    // Another user's file, left at 0644: flock needs no write access, so a
    // read-only descriptor still guards — all that is lost is our pid in it.
    let Some(fd) = open(path, libc::O_RDWR | libc::O_CREAT).or_else(|| open(path, libc::O_RDONLY))
    else {
        return Ok(None);
    };
    // SAFETY: fd is valid.
    if unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let mut buf = [0u8; 64];
        // SAFETY: fd valid, buf valid for its length.
        let n = unsafe { libc::pread(fd, buf.as_mut_ptr().cast(), buf.len(), 0) };
        let holder = String::from_utf8_lossy(&buf[..n.max(0) as usize])
            .trim()
            .to_string();
        // SAFETY: fd is ours.
        unsafe { libc::close(fd) };
        return Err(Taken {
            path: path.to_string(),
            holder,
        });
    }
    let pid = format!("{}\n", std::process::id());
    // SAFETY: fd valid; failures here cost only the pid in the file.
    unsafe {
        libc::fchmod(fd, 0o666);
        if libc::ftruncate(fd, 0) == 0 {
            libc::pwrite(fd, pid.as_ptr().cast(), pid.len(), 0);
        }
    }
    Ok(Some(NodeLock {
        fd,
        path: path.to_string(),
    }))
}

/// "pid 1234 (apk-spacenavigat)" — the holder named out of /proc/<pid>/comm,
/// because a refusal that says only "somebody has it" is one the operator
/// cannot act on. That is why the pid is written INTO the file.
pub fn describe_holder(holder: &str) -> String {
    if holder.is_empty() || !holder.chars().all(|c| c.is_ascii_digit()) {
        return "an unnamed process — the lock carries no pid".into();
    }
    match std::fs::read_to_string(format!("/proc/{holder}/comm")) {
        Ok(comm) if !comm.trim().is_empty() => format!("pid {holder} ({})", comm.trim()),
        _ => format!("pid {holder}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> String {
        let dir = std::env::temp_dir().join(format!(
            "apk-spacenav-lock-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().to_string()
    }

    #[test]
    fn the_path_is_named_for_the_node_in_the_first_writable_dir() {
        let dir = scratch();
        let dirs = vec!["/nonexistent/apk".to_string(), dir.clone()];
        assert_eq!(
            path_for("/dev/input/event9", &dirs),
            Some(format!("{dir}/apk-spacenavigator-dev-input-event9.lock"))
        );
        assert_eq!(
            path_for("", &dirs),
            Some(format!("{dir}/apk-spacenavigator-nonode.lock"))
        );
        assert_eq!(
            path_for("/dev/input/event9", &["/nonexistent/apk".to_string()]),
            None
        );
    }

    /// `check-node-lock-order.py`'s subject, by behaviour: a second claim on
    /// one node is refused, and the refusal names the first holder's pid.
    #[test]
    fn a_second_reader_of_one_node_is_refused_by_name() {
        let path = path_for("/dev/input/event-test", &[scratch()]).unwrap();
        let first = take(&path).expect("free").expect("opened");
        let taken = take(&path).expect_err("the node is held");
        assert_eq!(taken.holder, std::process::id().to_string());
        assert!(describe_holder(&taken.holder).starts_with(&format!("pid {}", std::process::id())));
        drop(first);
        assert!(take(&path).expect("released on drop").is_some());
    }

    #[test]
    fn a_lock_with_no_pid_names_nobody_rather_than_guessing() {
        assert_eq!(
            describe_holder(""),
            "an unnamed process — the lock carries no pid"
        );
        assert_eq!(
            describe_holder("12ab"),
            "an unnamed process — the lock carries no pid"
        );
    }
}
